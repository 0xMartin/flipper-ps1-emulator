import importlib.machinery
import importlib.util
import copy
import os
from pathlib import Path
import subprocess
import tempfile
import sys
import unittest
from unittest.mock import patch

SCRIPTS = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(SCRIPTS))

path = SCRIPTS / "flipper"
loader = importlib.machinery.SourceFileLoader("flipper_launcher", str(path))
spec = importlib.util.spec_from_loader(loader.name, loader)
workflow = importlib.util.module_from_spec(spec)
loader.exec_module(workflow)


class WorkflowTests(unittest.TestCase):
    def test_existing_container_is_not_taken_over(self):
        preview = workflow.Preview()
        with patch.object(workflow, "output", return_value=subprocess.CompletedProcess([], 0, "")):
            with self.assertRaisesRegex(RuntimeError, "already exists"):
                preview.ensure_available()
        with patch.object(preview, "owns_container", return_value=False), \
             patch.object(workflow.subprocess, "run") as run:
            preview.close()
            run.assert_not_called()

    def test_failed_reload_build_does_not_stop_the_app(self):
        preview = workflow.Preview()
        with patch.object(preview, "owns_container", return_value=True), \
             patch.object(preview, "running", return_value=True), \
             patch.object(preview, "build", side_effect=RuntimeError("build failed")), \
             patch.object(workflow, "run") as run:
            with self.assertRaisesRegex(RuntimeError, "build failed"):
                preview.reload()
            run.assert_not_called()

    def test_unavailable_audio_is_not_fatal(self):
        preview = workflow.Preview()
        with patch.object(workflow, "require_tool", side_effect=RuntimeError("no terminal")), \
             patch.object(workflow.subprocess, "Popen") as popen:
            preview.start_audio()
            popen.assert_not_called()

    def test_audio_relay_drops_audio_only_while_the_player_is_behind(self):
        backlog = [0]

        class Source:
            chunks = [b"\x01" * 4096, b"\x02" * 4096, b"\x03" * 4096, b""]

            def read1(self, _size):
                chunk = self.chunks.pop(0)
                backlog[0] = workflow.AUDIO_PIPE_LIMIT + 1 if chunk[:1] == b"\x02" else 0
                return chunk

        class Sink:
            def __init__(self):
                self.data, self.closed = b"", False

            def write(self, data):
                self.data += data

            def flush(self):
                pass

            def close(self):
                self.closed = True

        sink = Sink()
        workflow.relay_audio(Source(), sink, lambda: backlog[0])
        self.assertEqual(sink.data, b"\x01" * 4096 + b"\x03" * 4096)
        self.assertTrue(sink.closed)

    def test_pipe_backlog_counts_unread_bytes(self):
        read_end, write_end = os.pipe()
        try:
            os.write(write_end, bytes(5000))
            self.assertEqual(workflow.pipe_backlog(read_end), 5000)
        finally:
            os.close(read_end)
            os.close(write_end)

    def test_import_requires_confirmation(self):
        with patch.object(workflow.workflow, "image_ready", return_value=False), \
             patch.object(workflow.workflow, "legacy_image", return_value=None), \
             patch.object(workflow, "confirm", return_value=False), \
             patch.object(workflow, "run") as run:
            with self.assertRaisesRegex(RuntimeError, "declined"):
                workflow.ensure_os()
            run.assert_not_called()

    def test_confirmed_import_invokes_python_workflow(self):
        with patch.object(workflow.workflow, "image_ready", return_value=False), \
             patch.object(workflow.workflow, "legacy_image", return_value=None), \
             patch.object(workflow, "confirm", return_value=True), \
             patch.object(workflow, "require_tool", return_value=True), \
             patch.object(workflow, "run") as run:
            workflow.ensure_os()
            run.assert_called_once_with(
                [workflow.sys.executable, workflow.SCRIPTS / "workflow.py", "import-os"])

    def test_existing_os_requires_explicit_approval(self):
        image_id = "sha256:" + "a" * 64
        with patch.object(workflow.workflow, "image_ready", return_value=False), \
             patch.object(workflow.workflow, "legacy_image", return_value=image_id), \
             patch.object(workflow, "confirm", side_effect=[False, False]), \
             patch.object(workflow.workflow, "adopt_legacy_image") as adopt, \
             patch.object(workflow, "run") as run:
            with self.assertRaisesRegex(RuntimeError, "declined"):
                workflow.ensure_os()
            adopt.assert_not_called()
            run.assert_not_called()
        with patch.object(workflow.workflow, "image_ready", return_value=False), \
             patch.object(workflow.workflow, "legacy_image", return_value=image_id), \
             patch.object(workflow, "confirm", return_value=True), \
             patch.object(workflow.workflow, "adopt_legacy_image") as adopt, \
             patch.object(workflow, "run") as run:
            workflow.ensure_os()
            adopt.assert_called_once_with(workflow.CONFIG, image_id)
            run.assert_not_called()

    def test_build_and_preview_invoke_python_workflow(self):
        preview = workflow.Preview()
        with patch.object(workflow, "run") as run, \
             patch.object(preview, "ensure_available"), \
             patch.object(workflow, "ensure_os"), \
             patch.object(preview, "owns_container", return_value=True), \
             patch.object(preview, "running", return_value=True), \
             patch.object(preview, "start_audio"):
            preview.build()
            preview.start()
            self.assertEqual(run.call_args_list[0].args[0],
                             [workflow.sys.executable, workflow.SCRIPTS / "workflow.py", "build"])
            self.assertEqual(run.call_args_list[1].args[0],
                             [workflow.sys.executable, workflow.SCRIPTS / "workflow.py", "run"])
            self.assertEqual(run.call_args_list[1].kwargs["env"]["FLIPPER_SESSION_ID"], preview.session)


class ConfigurationTests(unittest.TestCase):
    def test_cast_mapping_defaults_overrides_and_generic_features(self):
        config = workflow.workflow.load_config()
        self.assertEqual(workflow.workflow.cast_args(config, {}), [])
        args = workflow.workflow.cast_args(config, {
            "FLIPPER_CAST_ENABLED": "1", "FLIPPER_CAST_BIND": "0.0.0.0",
            "FLIPPER_CAST_PORT": "19000", "FLIPPER_CAST_UDP_PORT": "19001",
            "FLIPPER_CAST_ADVERTISE_IP": "192.168.1.8",
        })
        self.assertIn("0.0.0.0:19000:19000/tcp", args)
        self.assertIn("0.0.0.0:19001:19001/udp", args)
        self.assertIn("PS1_CAST_ADVERTISE_IP=192.168.1.8", args)
        self.assertIn("PS1_CAST_PORT=19000", args)
        self.assertNotIn("--privileged", args)
        self.assertEqual(workflow.workflow.cargo_features(config, {"FLIPPER_CARGO_FEATURES": "cast-webrtc"}), "cast-webrtc")
        generic = copy.deepcopy(config)
        generic.pop("cast")
        generic["build"].pop("cargo_features", None)
        self.assertEqual(workflow.workflow.cast_args(generic, {}), [])
        self.assertEqual(workflow.workflow.cargo_features(generic, {}), "")
        generic["cast"] = {"enabled": True, "bind": "127.0.0.1", "http_port": 19002}
        args = workflow.workflow.cast_args(generic, {})
        self.assertIn("127.0.0.1:19002:19002/tcp", args)
        self.assertFalse(any("/udp" in arg for arg in args))
        self.assertIn("FLIPPER_CAST_PORT=19002", args)
        generic["cast"]["environment_prefix"] = "OTHER_APP_CAST"
        self.assertIn("OTHER_APP_CAST_PORT=19002", workflow.workflow.cast_args(generic, {}))
        generic["cast"]["environment_prefix"] = "invalid-prefix"
        with self.assertRaises(ValueError):
            workflow.workflow.cast_args(generic, {})

    def test_cast_rejects_invalid_overrides_even_when_disabled(self):
        config = workflow.workflow.load_config()
        for name, value in [
            ("FLIPPER_CAST_ENABLED", "yes"), ("FLIPPER_CAST_PORT", "0"),
            ("FLIPPER_CAST_UDP_PORT", "65536"), ("FLIPPER_CAST_BIND", "bad"),
            ("FLIPPER_CAST_ADVERTISE_IP", "0.0.0.0"),
        ]:
            with self.subTest(name=name), self.assertRaises(ValueError):
                workflow.workflow.cast_args(config, {name: value})
        with self.assertRaises(ValueError):
            workflow.workflow.cargo_features(config, {"FLIPPER_CARGO_FEATURES": "$(bad)"})

    def test_cast_run_preserves_local_preview_and_security_flags(self):
        config = workflow.workflow.load_config()
        with patch.dict(os.environ, {"FLIPPER_CAST_ENABLED": "1", "FLIPPER_CAST_BIND": "0.0.0.0"}, clear=True), \
             patch.object(workflow.workflow, "image_ready", return_value=True), \
             patch.object(workflow.workflow, "deployment_args", return_value=[]), \
             patch.object(workflow.workflow, "host_ids", return_value=(1000, 1000)), \
             patch.object(workflow.workflow.subprocess, "run", side_effect=[
                 subprocess.CompletedProcess([], 1), subprocess.CompletedProcess([], 0)]), \
             patch.object(workflow.workflow, "run") as run:
            workflow.workflow.run_emulator(config)
        args = run.call_args_list[0].args[0]
        for flag in ("--read-only", "--cap-drop", "ALL", "--security-opt", "no-new-privileges"):
            self.assertIn(flag, args)
        self.assertEqual(args[args.index("--user") + 1], "1000:1000")
        self.assertFalse(any("/etc/passwd" in arg for arg in args))
        self.assertIn("127.0.0.1:18899:8899", args)
        self.assertIn("0.0.0.0:18900:18900/tcp", args)
        self.assertNotIn("--privileged", args)
        self.assertEqual(args[args.index("--name") + 1], config["app"]["name"])

    def test_containers_run_as_the_host_user(self):
        with patch.object(workflow.workflow.os, "getuid", return_value=1001), \
             patch.object(workflow.workflow.os, "getgid", return_value=1002):
            self.assertEqual(workflow.workflow.host_ids(), (1001, 1002))
        with patch.object(workflow.workflow.os, "getuid", return_value=0):
            self.assertEqual(workflow.workflow.host_ids(), (1000, 1000))

    def test_other_host_ids_get_passwd_and_group_entries(self):
        image_files = {"/etc/passwd": "root:x:0:0::/root:/bin/sh\nuser:x:1000:1000::/home/user:/bin/bash\n",
                       "/etc/group": "root:x:0:\ndialout:x:20:\n"}

        def cat(args, **_kwargs):
            return subprocess.CompletedProcess(args, 0, image_files[args[-1]])

        with tempfile.TemporaryDirectory() as directory, \
             patch.object(workflow.workflow, "ROOT", Path(directory)), \
             patch.object(workflow.workflow.subprocess, "run", side_effect=cat):
            self.assertEqual(workflow.workflow.identity_mounts("image", 1000, 1000), [])
            args = workflow.workflow.identity_mounts("image", 501, 20)
            identity = Path(directory) / "build" / "preview-identity"
            passwd = (identity / "passwd").read_text()
            group = (identity / "group").read_text()
        self.assertIn("flipper:x:501:20:", passwd)
        self.assertIn("user:x:1000:1000:", passwd)
        self.assertEqual(group, image_files["/etc/group"])
        self.assertTrue(all(arg.endswith(",readonly") for arg in args[1::2]))
        self.assertEqual([arg.split("dst=")[1] for arg in args[1::2]],
                         ["/etc/passwd,readonly", "/etc/group,readonly"])

    def test_release_identity_changes_with_every_os_setting(self):
        config = workflow.workflow.load_config()
        original = workflow.workflow.os_image(config)
        for key, value in {
            "url": "https://example.com/another.img.zst",
            "archive_sha256": "a" * 64,
            "image_sha256": "b" * 64,
            "partition_offset": 0,
            "subvolume": "@Other",
        }.items():
            changed = copy.deepcopy(config)
            changed["os"][key] = value
            with self.subTest(key=key):
                self.assertNotEqual(original, workflow.workflow.os_image(changed))

    def test_image_metadata_and_docker_errors_are_not_ignored(self):
        config = workflow.workflow.load_config()
        found = subprocess.CompletedProcess([], 0, "sha256:example\n")
        wrong = subprocess.CompletedProcess([], 0, "wrong\n")
        with patch.object(workflow.workflow.subprocess, "run", side_effect=[found, wrong]):
            with self.assertRaisesRegex(RuntimeError, "incorrect release metadata"):
                workflow.workflow.image_ready(config)
        with patch.object(workflow.workflow.subprocess, "run",
                          side_effect=subprocess.CalledProcessError(1, ["docker"])):
            with self.assertRaises(subprocess.CalledProcessError):
                workflow.workflow.image_ready(config)

    def test_adopted_image_is_accepted_but_not_reported_as_verified(self):
        config = workflow.workflow.load_config()
        found = subprocess.CompletedProcess([], 0, "sha256:example\n")
        assumed = subprocess.CompletedProcess([], 0, f"assumed:{workflow.workflow.os_identity(config)}\n")
        with patch.object(workflow.workflow.subprocess, "run", side_effect=[found, assumed]), \
             patch("sys.stderr") as stderr:
            self.assertTrue(workflow.workflow.image_ready(config))
            self.assertIn("has not been verified", "".join(call.args[0] for call in stderr.write.call_args_list))

    def test_legacy_image_must_be_linux_arm64(self):
        found = subprocess.CompletedProcess([], 0, "sha256:example\n")
        wrong_platform = subprocess.CompletedProcess([], 0, f"sha256:{'a' * 64} linux/amd64\n")
        with patch.object(workflow.workflow.subprocess, "run", side_effect=[found, wrong_platform]):
            with self.assertRaisesRegex(RuntimeError, "unsupported platform"):
                workflow.workflow.legacy_image()

    def test_import_rejects_bad_cached_image_without_overwriting(self):
        config = workflow.workflow.load_config()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            image = root / "build" / "os-images" / f"{workflow.workflow.os_identity(config)}.img"
            image.parent.mkdir(parents=True)
            image.write_bytes(b"invalid image")
            with patch.object(workflow.workflow, "ROOT", root), \
                 patch.object(workflow.workflow, "image_ready", return_value=False), \
                 patch.object(workflow.workflow, "run") as run:
                with self.assertRaisesRegex(RuntimeError, "SHA-256 mismatch"):
                    workflow.workflow.import_os(config)
                run.assert_not_called()
            self.assertEqual(image.read_bytes(), b"invalid image")

    def test_mount_overrides_permissions_and_creation(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            source = root / "input"
            source.mkdir()
            state = root / "state"
            config = {"mount": [
                {"source": "unused", "target": "/inputs", "environment": "TEST_INPUT",
                 "kind": "directory", "read_only": True},
                {"source": str(state), "target": "/state", "environment": "TEST_STATE",
                 "kind": "directory", "read_only": False, "create": True},
            ]}
            with patch.dict(os.environ, {"TEST_INPUT": str(source)}, clear=True):
                args = workflow.workflow.mount_args(config)
            self.assertIn(f"type=bind,src={source},dst=/inputs,readonly", args)
            self.assertIn(f"type=bind,src={state},dst=/state", args)
            self.assertIn("TEST_INPUT=/inputs", args)
            self.assertTrue(state.is_dir())
            config["mount"][0]["source"] = str(root / "missing")
            with patch.dict(os.environ, {}, clear=True), self.assertRaisesRegex(RuntimeError, "Missing directory"):
                workflow.workflow.mount_args(config)


if __name__ == "__main__":
    unittest.main()
