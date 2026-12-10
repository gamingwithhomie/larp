"""Tests for tools/ab.py: python3 -I tools/test_ab.py"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import ab  # noqa: E402


def bits(number, switches=1):
    """Same as phase_bits in crates/larp-gpu/src/ab.rs."""
    every = (1 << switches) - 1
    at = number & every
    return at if number >> switches & 1 == 0 else every ^ at


def run(count, on_ms=9.0, off_ms=10.0, frames=600, skip=(), short=()):
    """One flag, `count` phases; the flag on runs at `on_ms` a frame."""
    phases = {}
    for n in range(count):
        if n in skip:
            continue
        b = bits(n)
        ms = on_ms if b else off_ms
        phases[n] = dict(bits=b, on=["LARP_X"] if b else [], frames=frames // 3 if n in short else frames,
                         image=ms, draws=1000.0, cpu=ms / 2)
    return phases


def result(phases):
    lines = []
    return ab.report(phases, out=lines.append)["LARP_X"], lines


class Verdicts(unittest.TestCase):
    def test_enough_pairs_give_a_gain(self):
        why, lines = result(run(24))
        self.assertIsNone(why)
        self.assertTrue(any("frames a second +11.1 %" in line for line in lines))

    def test_few_pairs_are_inconclusive(self):
        why, lines = result(run(8))
        self.assertIn("not ties", why)
        self.assertFalse(any("frames a second" in line for line in lines))

    def test_all_tied_pairs_are_inconclusive(self):
        why, _ = result(run(24, on_ms=10.0))
        self.assertIn("ties", why)

    def test_a_missing_phase_makes_it_inconclusive(self):
        why, lines = result(run(24, skip={7}))
        self.assertIn("missing", why)
        self.assertTrue(any("phases missing from the log: 7" == line for line in lines))

    def test_unequal_run_times_are_left_out(self):
        # Phases 1 and 2 are the on sides of the first two pairs.
        phases = run(24, short={1, 2})
        pairs, unbalanced = ab.pairs_of(phases, 0)
        self.assertEqual(unbalanced, 2)
        self.assertNotIn(1, [n for n, _ in pairs])
        _, lines = result(phases)
        self.assertTrue(any("2 left out: unequal run times" in line for line in lines))

    def test_raw_pairs_are_printed(self):
        _, lines = result(run(8))
        self.assertTrue(any("on phase 1 9.00 ms, off phase 0 10.00 ms" in line for line in lines))


if __name__ == "__main__":
    unittest.main()
