"""Terminal regressions, with the tui-test CLI installed."""

import json
from pathlib import Path
import subprocess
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


if __name__ == "__main__":
    unittest.main()
