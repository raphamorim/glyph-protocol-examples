"""Terminal regressions, with the tui-test CLI installed."""

import fcntl
import json
import os
from pathlib import Path
import pty
import re
import select
import struct
import subprocess
import termios
import time
import unittest
import uuid


ROOT = Path(__file__).resolve().parents[1]
BINARY = ROOT / "target/debug/uncurses-glyph-protocol-example"


class TerminalTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        subprocess.run(["cargo", "build", "--locked", "--quiet"], cwd=ROOT, check=True)

    def setUp(self):
        self.session = "uncurses-" + uuid.uuid4().hex

    def tui(self, *args):
        result = subprocess.run(
            ["tui-test", args[0], "--session", self.session, *args[1:]],
            capture_output=True,
            text=True,
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        return result.stdout

    def start(self, rows, *command):
        self.tui(
            "run",
            "--backend", "alacritty",
            "--cols", "80",
            "--rows", str(rows),
            "--cwd", str(ROOT),
            "--env", "TERM_PROGRAM=alacritty",
            "--env", "TERM=xterm-256color",
            *command,
        )
        self.addCleanup(self.tui, "close")

    def test_probe_preserves_normal_screen_text(self):
        self.start(24, "/bin/sh", "-c", 'printf sentinel; exec "$1"', "demo", str(BINARY))
        self.tui("expect", "text", "Press any key to quit.")
        self.tui("key", "press", "q")
        self.tui("wait", "exit", "--timeout", "10000")
        state = json.loads(self.tui("state", "--json"))["data"]
        self.assertEqual(state["exited"], 0)
        self.assertEqual(state["text"].strip(), "sentinel")
        self.assertFalse(state["modes"]["alternate_screen"])

    def test_growing_short_window_draws_new_rows(self):
        self.start(5, str(BINARY))
        self.tui("expect", "text", "uncurses: Glyph Protocol")
        self.tui("resize", "80", "24")
        self.tui("expect", "text", "Press any key to quit.", "--timeout", "2000")
        self.tui("expect", "text", "* vg sunset (vg not advertised)")
        self.tui("key", "press", "q")
        self.tui("wait", "exit", "--timeout", "10000")
        state = json.loads(self.tui("state", "--json"))["data"]
        self.assertEqual(state["exited"], 0)
        self.assertFalse(state["modes"]["alternate_screen"])

    def test_emoji_use_text_fallbacks_without_vg(self):
        self.start(24, str(BINARY))
        self.tui("expect", "text", "Noto sunglasses (vg not advertised)")
        self.tui("expect", "text", "Twemoji cat (vg not advertised)")
        self.tui("key", "press", "q")
        self.tui("wait", "exit", "--timeout", "10000")
        state = json.loads(self.tui("state", "--json"))["data"]
        self.assertEqual(state["exited"], 0)

    def test_resize_during_startup_waits(self):
        for phase in ("capabilities", "registration"):
            with self.subTest(phase=phase):
                master, slave = pty.openpty()
                fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 5, 80, 0, 0))
                env = dict(os.environ, TERM="xterm-256color", TERM_PROGRAM="rio")
                env.pop("TMUX", None)
                process = subprocess.Popen(
                    [BINARY], stdin=slave, stdout=slave, stderr=slave, env=env
                )
                output = bytearray()

                def read_until(pattern):
                    deadline = time.monotonic() + 3
                    while time.monotonic() < deadline:
                        match = re.search(pattern, output)
                        if match:
                            return match
                        if select.select([master], [], [], 0.1)[0]:
                            output.extend(os.read(master, 65536))
                        self.assertIsNone(process.poll(), repr(bytes(output)))
                    self.fail(f"Missing {pattern!r} in {bytes(output)!r}")

                try:
                    read_until(rb"\x1b\[(?:0)?c")
                    if phase == "registration":
                        os.write(master, b"\x1b_25a1;s;fmt=glyf\x1b\\\x1b[?1;2c")
                        codepoint = read_until(
                            rb"\x1b_25a1;r;cp=([0-9a-f]+);[^\x1b]*\x1b\\"
                        )[1]
                        reply = b"\x1b_25a1;r;cp=" + codepoint + b";status=0\x1b\\"
                    else:
                        reply = b"\x1b[?1;2c"

                    fcntl.ioctl(
                        slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0)
                    )
                    # The resize precedes the reply in the same input batch.
                    os.write(master, b"\x1b[48;24;80;0;0t" + reply)
                    read_until(rb"Press any key to quit\.")
                    os.write(master, b"q")
                    self.assertEqual(process.wait(timeout=5), 0)
                finally:
                    if process.poll() is None:
                        process.terminate()
                        process.wait(timeout=5)
                    os.close(master)
                    os.close(slave)


if __name__ == "__main__":
    unittest.main()
