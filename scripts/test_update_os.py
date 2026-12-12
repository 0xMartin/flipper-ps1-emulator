import copy
import hashlib
import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import workflow


spec = importlib.util.spec_from_file_location("update_os", Path(__file__).with_name("update-os.py"))
updater = importlib.util.module_from_spec(spec)
spec.loader.exec_module(updater)


class UpdateOsTests(unittest.TestCase):
    def setUp(self):
        self.config = workflow.load_config()
        self.archive = b"example compressed archive"
        self.image = b"example decompressed image"
        self.entry = {
            "path": "debian-512-sige5-2520.img.zst",
            "sha256": hashlib.sha256(self.archive).hexdigest(),
            "size": len(self.archive),
        }

    def test_selects_latest_regular_build_and_matching_variant(self):
        listing = {"directories": [{"name": "2515/"}, {"name": "2519-test/"},
                                   {"name": "2520/"}, {"name": "2519/"}]}
        manifest = {"build": {"number": 2520}, "files": [self.entry]}
        with patch.object(updater, "fetch_manifest", side_effect=[listing, manifest]):
            self.assertEqual(updater.find_update(self.config), (2515, 2520, self.entry))

    def test_refuses_missing_image_and_nonofficial_url(self):
        listing = {"directories": [{"name": "2520/"}]}
        with patch.object(updater, "fetch_manifest",
                          side_effect=[listing, {"build": {"number": 2520}, "files": []}]):
            with self.assertRaisesRegex(ValueError, "does not provide"):
                updater.find_update(self.config)
        config = copy.deepcopy(self.config)
        config["os"]["url"] = "https://example.com/image.img.zst"
        with self.assertRaisesRegex(ValueError, "not a regular official"):
            updater.find_update(config)

    def test_does_not_downgrade(self):
        listing = {"directories": [{"name": "2514/"}]}
        with patch.object(updater, "fetch_manifest", return_value=listing) as fetch:
            self.assertEqual(updater.find_update(self.config), (2515, 2514, None))
            fetch.assert_called_once()

    def test_declined_update_does_not_download_or_modify(self):
        with patch.object(updater, "find_update", return_value=(2515, 2520, self.entry)), \
             patch.object(workflow, "confirm", return_value=False), \
             patch.object(workflow, "run") as run:
            updater.main()
            run.assert_not_called()

    def test_successful_update_preserves_config_and_reuses_cached_image(self):
        original = workflow.CONFIG_PATH.read_bytes()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / "flipper-build.toml"
            path.write_bytes(original)

            def fake_run(args, **kwargs):
                if args[0] == "curl":
                    Path(args[args.index("-o") + 1]).write_bytes(self.archive)
                elif args[0] == "zstd":
                    Path(args[args.index("-o") + 1]).write_bytes(self.image)

            with patch.object(workflow, "ROOT", root), \
                 patch.object(workflow, "CONFIG_PATH", path), \
                 patch.object(updater, "find_update", return_value=(2515, 2520, self.entry)), \
                 patch.object(workflow, "confirm", return_value=True), \
                 patch.object(updater.shutil, "which", return_value="/usr/bin/tool"), \
                 patch.object(workflow, "run", side_effect=fake_run), \
                 patch.object(updater, "verify_layout") as verify:
                updater.main()
                verify.assert_called_once()
            config = workflow.load_config(path)
            self.assertEqual(config["os"]["url"], updater.BASE + "2520/" + self.entry["path"])
            self.assertEqual(config["os"]["archive_sha256"], self.entry["sha256"])
            self.assertEqual(config["os"]["image_sha256"], hashlib.sha256(self.image).hexdigest())
            self.assertEqual(config["mount"], self.config["mount"])
            self.assertTrue(path.read_text().startswith("# To change releases"))
            cached = root / "build" / "os-images" / f"{workflow.os_identity(config)}.img"
            self.assertEqual(cached.read_bytes(), self.image)

    def test_bad_checksum_and_concurrent_edit_never_change_config(self):
        original = workflow.CONFIG_PATH.read_bytes()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / "flipper-build.toml"
            path.write_bytes(original)
            def fake_run(args, **kwargs):
                if args[0] == "curl":
                    Path(args[args.index("-o") + 1]).write_bytes(b"wrong")
            with patch.object(workflow, "ROOT", root), \
                 patch.object(workflow, "CONFIG_PATH", path), \
                 patch.object(updater, "find_update", return_value=(2515, 2520, self.entry)), \
                 patch.object(workflow, "confirm", return_value=True), \
                 patch.object(updater.shutil, "which", return_value="/usr/bin/tool"), \
                 patch.object(workflow, "run", side_effect=fake_run), \
                 patch.object(updater, "verify_layout") as verify:
                with self.assertRaisesRegex(RuntimeError, "does not match"):
                    updater.main()
                verify.assert_not_called()
            self.assertEqual(path.read_bytes(), original)
            path.write_bytes(original + b"\n# modified\n")
            with self.assertRaisesRegex(RuntimeError, "changed during update"):
                updater.update_config(path, original, {"url": "https://example.com/image.img.zst"})

    def test_invalid_disk_layout_does_not_change_config(self):
        original = workflow.CONFIG_PATH.read_bytes()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / "flipper-build.toml"
            path.write_bytes(original)
            def fake_run(args, **kwargs):
                if args[0] == "curl":
                    Path(args[args.index("-o") + 1]).write_bytes(self.archive)
                elif args[0] == "zstd":
                    Path(args[args.index("-o") + 1]).write_bytes(self.image)
            with patch.object(workflow, "ROOT", root), \
                 patch.object(workflow, "CONFIG_PATH", path), \
                 patch.object(updater, "find_update", return_value=(2515, 2520, self.entry)), \
                 patch.object(workflow, "confirm", return_value=True), \
                 patch.object(updater.shutil, "which", return_value="/usr/bin/tool"), \
                 patch.object(workflow, "run", side_effect=fake_run), \
                 patch.object(updater, "verify_layout", side_effect=RuntimeError("invalid filesystem")):
                with self.assertRaisesRegex(RuntimeError, "invalid filesystem"):
                    updater.main()
            self.assertEqual(path.read_bytes(), original)
            self.assertEqual(list((root / "build" / "os-images").iterdir()), [])


if __name__ == "__main__":
    unittest.main()
