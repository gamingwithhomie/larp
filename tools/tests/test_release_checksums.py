import hashlib
from pathlib import Path
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from generate_release_checksums import generate_manifest, is_safe_asset_name


class ReleaseChecksumTests(unittest.TestCase):
    def test_manifest_is_sorted_and_supports_spaces(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "zeta asset.zip").write_bytes(b"zeta")
            (root / "alpha.zip").write_bytes(b"alpha")
            (root / "nested").mkdir()

            manifest = generate_manifest(root)
            lines = manifest.read_text(encoding="utf-8").splitlines()

            self.assertEqual(
                lines,
                [
                    f"{hashlib.sha256(b'alpha').hexdigest()}  alpha.zip",
                    f"{hashlib.sha256(b'zeta').hexdigest()}  zeta asset.zip",
                ],
            )
            self.assertNotIn("SHA256SUMS.txt", "\n".join(lines))

            first_contents = manifest.read_bytes()
            generate_manifest(root)
            self.assertEqual(manifest.read_bytes(), first_contents)

    def test_empty_directory_is_rejected(self):
        with tempfile.TemporaryDirectory() as temporary:
            with self.assertRaisesRegex(ValueError, "No release assets"):
                generate_manifest(Path(temporary))

    def test_unsafe_asset_names_are_rejected(self):
        unsafe_names = (
            "../escape.zip",
            "folder/asset.zip",
            "folder\\asset.zip",
            "asset:stream.zip",
            "bad\nname.zip",
            "bad?name.zip",
            "NUL.txt",
            "trailing.",
        )
        for name in unsafe_names:
            with self.subTest(name=name):
                self.assertFalse(is_safe_asset_name(name))
        self.assertTrue(is_safe_asset_name("release asset.zip"))

    def test_symlink_asset_is_rejected(self):
        with tempfile.TemporaryDirectory() as temporary:
            parent = Path(temporary)
            root = parent / "assets"
            root.mkdir()
            target = parent / "outside.bin"
            target.write_bytes(b"outside the asset directory")
            link = root / "asset.zip"
            try:
                link.symlink_to(target)
            except (OSError, NotImplementedError):
                self.skipTest("symlink creation is not available on this host")

            with self.assertRaisesRegex(ValueError, "Symlink release asset"):
                generate_manifest(root)


if __name__ == "__main__":
    unittest.main()