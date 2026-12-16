import copy
import hashlib
import importlib.machinery
import importlib.util
from pathlib import Path
import subprocess
import tempfile
import sys
import tomllib
import unittest
from unittest.mock import patch

SCRIPTS = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(SCRIPTS))
import workflow  # noqa: E402


loader = importlib.machinery.SourceFileLoader("update_os", str(SCRIPTS / "update-os"))
spec = importlib.util.spec_from_loader(loader.name, loader)
updater = importlib.util.module_from_spec(spec)
spec.loader.exec_module(updater)


class UpdateOsTests(unittest.TestCase):
    def setUp(self):
        self.original = f'''# To change releases, update the URL and both SHA-256 values together.
[os]
url = "https://dl-linux-images.flipp.dev/full-img/2515/debian-512-sige5-2515.img.zst"
archive_sha256 = "{"a" * 64}"
image_sha256 = "{"b" * 64}"
partition_offset = 67108864
subvolume = "@Minimal"

[app]
name = "flipstation1"

[build]
dockerfile = "scripts/docker/Dockerfile"
image = "flipstation1-rust-build:local"
tools_dir = "build/flipctl-tools"
cargo_home = "build/rust-cargo"
target_dir = "build/rust-ui"
packaging_files = ["packaging/flipctl/AppRun"]

[emulator]
port = 18899

[[mount]]
source = "roms"
target = "/inputs/roms"
environment = "PS1_ROMS_DIR"
kind = "directory"
read_only = true
'''.encode()
        self.config = tomllib.loads(self.original.decode())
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
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "Flipper.toml"
            path.write_bytes(self.original)
            with patch.object(workflow, "CONFIG_PATH", path), \
                 patch.object(updater, "find_update", return_value=(2515, 2520, self.entry)), \
                 patch.object(workflow, "confirm", return_value=False), \
                 patch.object(workflow, "run") as run:
                updater.main()
                run.assert_not_called()
            self.assertEqual(path.read_bytes(), self.original)

    def test_successful_update_preserves_config_and_reuses_cached_image(self):
        original = self.original
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / "Flipper.toml"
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
            self.assertEqual(config["build"], self.config["build"])
            self.assertTrue(path.read_text().startswith("# To change releases"))
            cached = root / "build" / "os-images" / f"{workflow.os_identity(config)}.img"
            self.assertEqual(cached.read_bytes(), self.image)

    def test_bad_checksum_and_concurrent_edit_never_change_config(self):
        original = self.original
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / "Flipper.toml"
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
        original = self.original
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / "Flipper.toml"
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
            archive = root / "build" / "os-images" / f"archive-{self.entry['sha256']}.img.zst"
            self.assertEqual(archive.read_bytes(), self.archive)

    def test_missing_minimal_requires_confirmation_to_use_basic(self):
        original = self.original
        missing = subprocess.CalledProcessError(42, ["docker"])
        for approved in (False, True):
            with self.subTest(approved=approved), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                path = root / "Flipper.toml"
                path.write_bytes(original)
                cache = root / "build" / "os-images"
                cache.mkdir(parents=True)
                (cache / f"archive-{self.entry['sha256']}.img.zst").write_bytes(self.archive)

                def fake_run(args, **kwargs):
                    if args[0] == "zstd":
                        Path(args[args.index("-o") + 1]).write_bytes(self.image)
                    self.assertNotEqual(args[0], "curl")

                with patch.object(workflow, "ROOT", root), \
                     patch.object(workflow, "CONFIG_PATH", path), \
                     patch.object(updater, "find_update", return_value=(2515, 2520, self.entry)), \
                     patch.object(workflow, "confirm", side_effect=[True, approved]), \
                     patch.object(updater.shutil, "which", return_value="/usr/bin/tool"), \
                     patch.object(workflow, "run", side_effect=fake_run), \
                     patch.object(updater, "verify_layout", side_effect=[missing, None]) as verify:
                    updater.main()
                self.assertEqual([call.args[2] for call in verify.call_args_list],
                                 ["@Minimal", "@Basic"])
                if approved:
                    self.assertEqual(workflow.load_config(path)["os"]["subvolume"], "@Basic")
                else:
                    self.assertEqual(path.read_bytes(), original)

    def test_corrupt_cached_archive_is_not_used_or_overwritten(self):
        original = self.original
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / "Flipper.toml"
            path.write_bytes(original)
            cache = root / "build" / "os-images"
            cache.mkdir(parents=True)
            archive = cache / f"archive-{self.entry['sha256']}.img.zst"
            archive.write_bytes(b"corrupt")
            with patch.object(workflow, "ROOT", root), \
                 patch.object(workflow, "CONFIG_PATH", path), \
                 patch.object(updater, "find_update", return_value=(2515, 2520, self.entry)), \
                 patch.object(workflow, "confirm", return_value=True), \
                 patch.object(updater.shutil, "which", return_value="/usr/bin/tool"), \
                 patch.object(workflow, "run") as run:
                with self.assertRaisesRegex(RuntimeError, "Cached archive does not match"):
                    updater.main()
                self.assertEqual([call.args[0][0] for call in run.call_args_list], ["docker"])
            self.assertEqual(archive.read_bytes(), b"corrupt")
            self.assertEqual(path.read_bytes(), original)


if __name__ == "__main__":
    unittest.main()
