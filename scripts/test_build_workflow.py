import importlib.machinery
import importlib.util
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch


path = Path(__file__).with_name("build.sh")
loader = importlib.machinery.SourceFileLoader("build_workflow", str(path))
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

    def test_import_requires_confirmation(self):
        missing = subprocess.CompletedProcess([], 1, "")
        with patch.object(workflow, "output", return_value=missing), \
             patch.object(workflow, "confirm", return_value=False), \
             patch.object(workflow, "run") as run:
            with self.assertRaisesRegex(RuntimeError, "declined"):
                workflow.ensure_os()
            run.assert_not_called()


if __name__ == "__main__":
    unittest.main()
