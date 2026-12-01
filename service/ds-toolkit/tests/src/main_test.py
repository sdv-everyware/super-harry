# Copyright 2025 The Android Open Source Project
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#      http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.
import unittest
from unittest.mock import patch, MagicMock
import sys
import os
import json
import io
import subprocess

# Add the toolkit src directory to the Python path
sys.path.insert(
    0, os.path.abspath(os.path.join(os.path.dirname(__file__), "../../src"))
)

import main
import config_utils
import flash
import fetch
import fetch_utils
from config_utils import BuildType


class TestDsToolkit(unittest.TestCase):

    def setUp(self):
        self.maxDiff = None
        # Mock the template loading
        self.config_template = json.dumps(
            {
                "common": {"host_package": ""},
                "instances": [
                    {"name": "vm0", "disk": {"default_build": ""}},
                    {"name": "vm1", "disk": {"default_build": ""}},
                ],
            }
        )
        self.config_template_with_overlays = self.read_expected_output(
            "ds-multi-cvd-config-template.json"
        )

    def read_expected_output(self, filename):
        # When running via atest, __file__ might be inside the zip/executable
        # which is not a real directory. We should try several common layouts.

        # Layout 1: Local development (tests/res relative to tests/src)
        # __file__ is service/ds-toolkit/tests/src/main_test.py
        current_file = os.path.abspath(__file__)
        current_dir = os.path.dirname(current_file)
        path = os.path.join(current_dir, "../res", filename)
        if os.path.exists(path) and os.path.isfile(path):
            with open(path, "r") as f:
                return f.read()

        # Layout 2: atest Layout
        # The resources are usually placed in a 'res' directory at the root of the test package.
        # We try to find the 'res' directory by climbing up from current_dir,
        # but avoiding paths that contain the executable filename itself as a directory.
        search_path = current_dir
        for _ in range(4):
            potential_res_dir = os.path.join(search_path, "tests/res")
            potential_path = os.path.join(potential_res_dir, filename)
            if os.path.exists(potential_path) and os.path.isfile(potential_path):
                with open(potential_path, "r") as f:
                    return f.read()

            potential_res_dir = os.path.join(search_path, "res")
            potential_path = os.path.join(potential_res_dir, filename)
            if os.path.exists(potential_path) and os.path.isfile(potential_path):
                with open(potential_path, "r") as f:
                    return f.read()

            search_path = os.path.dirname(search_path)

        raise FileNotFoundError(
            f"Could not find expected output file {filename}. "
            f"Current file: {current_file}, Search started at: {current_dir}"
        )

    # Main Command Tests
    @patch("main.launch")
    @patch("main.create_parser")
    @patch("main.get_build_type")
    def test_main_launch(self, mock_get_type, mock_create_parser, mock_launch):
        """
        Verifies that the 'launch' command correctly calls the launch function.

        This test simulates running the script with the 'launch' command argument.
        It ensures that the argument parser is created, the arguments are parsed,
        and the `launch` function from the `launch` module is invoked exactly once.
        """
        mock_parser = mock_create_parser.return_value
        mock_args = MagicMock()
        mock_args.command = "launch"
        mock_parser.parse_args.return_value = mock_args
        main.main()
        mock_launch.assert_called_once()

    @patch("main.flash")
    @patch("main.create_parser")
    @patch("main.get_build_type")
    def test_main_flash(self, mock_get_type, mock_create_parser, mock_flash):
        """
        Verifies that the 'flash' command correctly calls the flash function.

        This test simulates running the script with the 'flash' command argument.
        It checks that the `flash` function from the `flash` module is called
        exactly once after parsing the arguments.
        """
        mock_parser = mock_create_parser.return_value
        mock_args = MagicMock()
        mock_args.command = "flash"
        mock_parser.parse_args.return_value = mock_args
        main.main()
        mock_flash.assert_called_once()

    @patch("main.launch")
    @patch("main.create_parser")
    @patch("main.get_build_type")
    def test_main_host_tools_success(
        self, mock_get_type, mock_create_parser, mock_launch
    ):
        """Verifies --host_tools is allowed when at least one build is not AB."""
        mock_get_type.side_effect = [BuildType.LOCAL_BUILD_DIR, BuildType.AB_BUILD_ID]
        mock_parser = mock_create_parser.return_value
        mock_args = MagicMock()
        mock_args.command = "launch"
        mock_args.host_tools = "/my/host/tools"
        mock_parser.parse_args.return_value = mock_args
        main.main()
        mock_launch.assert_called_once()

    @patch("main.create_parser")
    @patch("main.get_build_type")
    def test_main_host_tools_error_both_ab(self, mock_get_type, mock_create_parser):
        """Verifies --host_tools raises error when both builds are AB builds."""
        mock_get_type.side_effect = [BuildType.AB_BUILD_ID, BuildType.AB_BUILD_ID]
        mock_parser = mock_create_parser.return_value
        mock_args = MagicMock()
        mock_args.command = "launch"
        mock_args.host_tools = "/my/host/tools"
        mock_parser.parse_args.return_value = mock_args
        captured_output = io.StringIO()
        sys.stdout = captured_output
        try:
            with self.assertRaises(SystemExit):
                main.main()
        finally:
            sys.stdout = sys.__stdout__
        expected = self.read_expected_output("test_main_host_tools_error_both_ab.txt")
        self.assertEqual(captured_output.getvalue(), expected)

    # Config Utils Tests
    @patch("config_utils.load_config_template")
    @patch("os.environ.get")
    @patch("os.makedirs")
    @patch("builtins.open", new_callable=unittest.mock.mock_open)
    def test_gen_config_launch_defaults(
        self, mock_open, mock_makedirs, mock_env_get, mock_load_config
    ):
        """
        Verifies that gen_config produces the correct default paths for launch mode (CVD).

        This test checks the configuration generation logic when the mode is set to 'launch'.
        It mocks the environment variables and the configuration template loading.
        It expects the generated configuration to use the Cuttlefish (cf) build target
        path (`.../sdv_har_cf`) for the disk image.
        """
        mock_env_get.return_value = "/top"
        mock_load_config.return_value = self.config_template
        args = MagicMock()
        args.sdv_ivi_build = None
        args.sdv_media_build = None
        args.sdv_ivi_target = ""
        args.sdv_media_target = ""
        args.host_tools = None
        args.output_file = "/tmp/out.json"
        ivi_type = config_utils.get_build_type(args.sdv_ivi_build)
        media_type = config_utils.get_build_type(args.sdv_media_build)
        config_utils.gen_config(
            args, ivi_type, media_type, args.output_file, mode="launch"
        )
        written_data = "".join(
            [call.args[0] for call in mock_open().write.call_args_list]
        )
        config = json.loads(written_data)
        self.assertEqual(
            config["instances"][0]["disk"]["default_build"],
            "/top/out/target/product/aosp_cf_x86_64_sdv_media",
        )

    @patch("config_utils.load_config_template")
    @patch("os.environ.get")
    @patch("os.makedirs")
    @patch("builtins.open", new_callable=unittest.mock.mock_open)
    def test_gen_config_flash_defaults(
        self, mock_open, mock_makedirs, mock_env_get, mock_load_config
    ):
        """
        Verifies that gen_config produces the correct default paths for flash mode (Hardware).

        This test checks the configuration generation logic when the mode is set to 'flash'.
        It mocks the environment variables and the configuration template loading.
        It expects the generated configuration to use the hardware (arm64) build target
        path (`.../sdv_har_arm64`) for the disk image, which is suitable for flashing
        physical devices.
        """
        mock_env_get.return_value = "/top"
        mock_load_config.return_value = self.config_template
        args = MagicMock()
        args.sdv_ivi_build = None
        args.sdv_media_build = None
        args.sdv_ivi_target = ""
        args.sdv_media_target = ""
        args.host_tools = None
        args.output_file = "/tmp/out.json"
        ivi_type = config_utils.get_build_type(args.sdv_ivi_build)
        media_type = config_utils.get_build_type(args.sdv_media_build)
        config_utils.gen_config(
            args, ivi_type, media_type, args.output_file, mode="flash"
        )
        written_data = "".join(
            [call.args[0] for call in mock_open().write.call_args_list]
        )
        config = json.loads(written_data)
        self.assertEqual(
            config["instances"][0]["disk"]["default_build"],
            "/top/out/target/product/aosp_cf_arm64_sdv_media",
        )

    @patch("config_utils.load_config_template")
    @patch("os.environ.get")
    @patch("os.makedirs")
    @patch("builtins.open", new_callable=unittest.mock.mock_open)
    def test_gen_config_single_media(
        self, mock_open, mock_makedirs, mock_env_get, mock_load_config
    ):
        mock_env_get.return_value = "/top"
        mock_load_config.return_value = self.config_template
        args = MagicMock()
        args.sdv_ivi_build = None
        args.sdv_media_build = "1234"
        args.sdv_ivi_target = ""
        args.sdv_media_target = ""
        args.host_tools = None
        args.output_file = "/tmp/out.json"
        ivi_type = config_utils.get_build_type(args.sdv_ivi_build)
        media_type = config_utils.get_build_type(args.sdv_media_build)
        config_utils.gen_config(
            args, ivi_type, media_type, args.output_file, mode="launch"
        )
        written_data = "".join(
            [call.args[0] for call in mock_open().write.call_args_list]
        )
        config = json.loads(written_data)
        self.assertEqual(len(config["instances"]), 1)
        self.assertEqual(config["instances"][0]["name"], "vm0")

    @patch("config_utils.load_config_template")
    @patch("os.environ.get")
    @patch("os.makedirs")
    @patch("builtins.open", new_callable=unittest.mock.mock_open)
    def test_gen_config_single_ivi(
        self, mock_open, mock_makedirs, mock_env_get, mock_load_config
    ):
        mock_env_get.return_value = "/top"
        mock_load_config.return_value = self.config_template_with_overlays
        args = MagicMock()
        args.sdv_ivi_build = "1234"
        args.sdv_media_build = None
        args.sdv_ivi_target = ""
        args.sdv_media_target = ""
        args.host_tools = None
        args.output_file = "/tmp/out.json"
        ivi_type = config_utils.get_build_type(args.sdv_ivi_build)
        media_type = config_utils.get_build_type(args.sdv_media_build)
        config_utils.gen_config(
            args, ivi_type, media_type, args.output_file, mode="launch"
        )
        written_data = "".join(
            [call.args[0] for call in mock_open().write.call_args_list]
        )
        config = json.loads(written_data)
        self.assertEqual(len(config["instances"]), 1)
        self.assertEqual(config["instances"][0]["name"], "vm1")
        self.assertNotIn("overlays", config["instances"][0]["graphics"]["displays"][0])

    @patch("config_utils.load_config_template")
    @patch("os.environ.get")
    @patch("os.makedirs")
    @patch("builtins.open", new_callable=unittest.mock.mock_open)
    def test_gen_config_host_tools(
        self, mock_open, mock_makedirs, mock_env_get, mock_load_config
    ):
        """Verifies gen_config populates host_package when --host_tools is provided."""
        mock_env_get.return_value = "/top"
        mock_load_config.return_value = self.config_template_with_overlays
        args = MagicMock()
        args.sdv_ivi_build = "/local/ivi"
        args.sdv_media_build = "/local/media"
        args.sdv_ivi_target = ""
        args.sdv_media_target = ""
        args.host_tools = "/custom/host/tools"
        args.output_file = "/tmp/out.json"
        config_utils.gen_config(
            args,
            BuildType.LOCAL_BUILD_DIR,
            BuildType.LOCAL_BUILD_DIR,
            args.output_file,
            mode="launch",
        )
        written_data = "".join(
            [call.args[0] for call in mock_open().write.call_args_list]
        )
        config = json.loads(written_data)
        self.assertEqual(config["common"]["host_package"], "/custom/host/tools")

    @patch("config_utils.load_config_template")
    @patch("os.environ.get")
    @patch("os.makedirs")
    @patch("builtins.open", new_callable=unittest.mock.mock_open)
    def test_gen_config_enable_mode_test_harness(
        self, mock_open, mock_makedirs, mock_env_get, mock_load_config
    ):
        mock_env_get.return_value = "/top"
        mock_load_config.return_value = self.config_template
        args = MagicMock()
        args.sdv_ivi_build = None
        args.sdv_media_build = None
        args.sdv_ivi_target = ""
        args.sdv_media_target = ""
        args.host_tools = None
        args.output_file = "/tmp/out.json"
        args.enable_mode_test_harness = True
        args.enable_mode_dev = False
        config_utils.gen_config(
            args,
            BuildType.DEFAULT_LOCAL_BUILD_DIR,
            BuildType.DEFAULT_LOCAL_BUILD_DIR,
            args.output_file,
            mode="launch",
        )
        written_data = "".join(
            [call.args[0] for call in mock_open().write.call_args_list]
        )
        config = json.loads(written_data)
        self.assertIn(
            "androidboot.sdv.harplatform.test_harness=1",
            config["instances"][0]["boot"]["extra_bootconfig_args"],
        )
        self.assertNotIn(
            "androidboot.sdv.harplatform.test_harness=1",
            config["instances"][1]["boot"]["extra_bootconfig_args"],
        )

    @patch("config_utils.load_config_template")
    @patch("os.environ.get")
    @patch("os.makedirs")
    @patch("builtins.open", new_callable=unittest.mock.mock_open)
    def test_gen_config_enable_mode_dev(
        self, mock_open, mock_makedirs, mock_env_get, mock_load_config
    ):
        mock_env_get.return_value = "/top"
        mock_load_config.return_value = self.config_template
        args = MagicMock()
        args.sdv_ivi_build = None
        args.sdv_media_build = None
        args.sdv_ivi_target = ""
        args.sdv_media_target = ""
        args.host_tools = None
        args.output_file = "/tmp/out.json"
        args.enable_mode_test_harness = False
        args.enable_mode_dev = True
        config_utils.gen_config(
            args,
            BuildType.DEFAULT_LOCAL_BUILD_DIR,
            BuildType.DEFAULT_LOCAL_BUILD_DIR,
            args.output_file,
            mode="launch",
        )
        written_data = "".join(
            [call.args[0] for call in mock_open().write.call_args_list]
        )
        config = json.loads(written_data)
        self.assertIn(
            "androidboot.sdv.har.enable_harry_rw_data=true",
            config["instances"][0]["boot"]["extra_bootconfig_args"],
        )
        self.assertNotIn(
            "androidboot.sdv.har.enable_harry_rw_data=true",
            config["instances"][1]["boot"]["extra_bootconfig_args"],
        )

    @patch("config_utils.load_config_template")
    @patch("os.environ.get")
    @patch("os.makedirs")
    @patch("builtins.open", new_callable=unittest.mock.mock_open)
    def test_gen_config_enable_mode_both(
        self, mock_open, mock_makedirs, mock_env_get, mock_load_config
    ):
        mock_env_get.return_value = "/top"
        mock_load_config.return_value = self.config_template
        args = MagicMock()
        args.sdv_ivi_build = None
        args.sdv_media_build = None
        args.sdv_ivi_target = ""
        args.sdv_media_target = ""
        args.host_tools = None
        args.output_file = "/tmp/out.json"
        args.enable_mode_test_harness = True
        args.enable_mode_dev = True
        config_utils.gen_config(
            args,
            BuildType.DEFAULT_LOCAL_BUILD_DIR,
            BuildType.DEFAULT_LOCAL_BUILD_DIR,
            args.output_file,
            mode="launch",
        )
        written_data = "".join(
            [call.args[0] for call in mock_open().write.call_args_list]
        )
        config = json.loads(written_data)
        extra_bootconfig = config["instances"][0]["boot"]["extra_bootconfig_args"]
        self.assertIn("androidboot.sdv.harplatform.test_harness=1", extra_bootconfig)
        self.assertIn("androidboot.sdv.har.enable_harry_rw_data=true", extra_bootconfig)

    # Flash Tests
    @patch("flash.run_local_flash")
    @patch("os.environ.get")
    def test_flash_enable_mode_test_harness(self, mock_env_get, mock_run_local):
        mock_env_get.return_value = "/top"
        args = MagicMock()
        args.sdv_ivi_build = None
        args.sdv_media_build = None
        args.sdv_media_target = ""
        args.ip = "1.2.3.4"
        args.dry_run = False
        args.enable_mode_test_harness = True
        args.enable_mode_dev = False
        flash.flash(args, BuildType.NONE, BuildType.NONE)
        mock_run_local.assert_called_once()
        self.assertEqual(
            mock_run_local.call_args[0][3],
            "sdv_8255/sdv-media-har-dual_test-harness.json",
        )

    @patch("flash.run_local_flash")
    @patch("os.environ.get")
    def test_flash_enable_mode_dev(self, mock_env_get, mock_run_local):
        mock_env_get.return_value = "/top"
        args = MagicMock()
        args.sdv_ivi_build = None
        args.sdv_media_build = None
        args.sdv_media_target = ""
        args.ip = "1.2.3.4"
        args.dry_run = False
        args.enable_mode_test_harness = False
        args.enable_mode_dev = True
        flash.flash(args, BuildType.NONE, BuildType.NONE)
        mock_run_local.assert_called_once()
        self.assertEqual(
            mock_run_local.call_args[0][3],
            "sdv_8255/sdv-media-har-dual_dev.json",
        )

    @patch("flash.run_local_flash")
    @patch("os.environ.get")
    def test_flash_default_media(self, mock_env_get, mock_run_local):
        """
        Verifies that flash defaults to Media when no component is specified and calls the local flasher.

        This test ensures that if the user runs the flash command without specifying
        a component (IVI or Media), it defaults to flashing Media. It also verifies
        that `run_local_flash` is called with the correct default local build path
        (`sdv_har_arm64`).
        """
        mock_env_get.return_value = "/top"
        args = MagicMock()
        args.sdv_ivi_build = None
        args.sdv_media_build = None
        args.sdv_media_target = ""
        args.ip = "1.2.3.4"
        args.dry_run = False
        flash.flash(args, BuildType.NONE, BuildType.NONE)
        mock_run_local.assert_called_once()
        self.assertIn("aosp_cf_arm64_sdv_media", mock_run_local.call_args[0][1])

    @patch("subprocess.run")
    @patch("os.environ.get")
    @patch("os.path.exists")
    def test_flash_local_media_output(self, mock_exists, mock_env_get, mock_run):
        """
        Verifies the stdout output when flashing local Media build.

        This test checks the exact text output printed to stdout when flashing
        a local SDV Media build. It captures the output and compares it against
        the expected content in `test_flash_local_media.txt`, ensuring that the
        build paths and command arguments are printed correctly.
        """
        mock_env_get.return_value = "/top"
        mock_exists.return_value = True
        args = MagicMock()
        args.sdv_ivi_build = None
        args.sdv_media_build = None
        args.sdv_media_target = ""
        args.ip = "1.2.3.4"
        args.dry_run = False
        args.host_trace = False

        captured_output = io.StringIO()
        sys.stdout = captured_output
        try:
            flash.flash(
                args,
                BuildType.NONE,
                BuildType.NONE,
            )
        finally:
            sys.stdout = sys.__stdout__

        expected = self.read_expected_output("test_flash_local_media.txt")
        self.assertEqual(captured_output.getvalue(), expected)

    @patch("subprocess.run")
    @patch("os.environ.get")
    @patch("os.path.exists")
    def test_flash_local_media_host_trace_output(
        self, mock_exists, mock_env_get, mock_run
    ):
        """
        Verifies the stdout output when flashing local Media build with --host-trace.
        """
        mock_env_get.return_value = "/top"
        mock_exists.return_value = True
        args = MagicMock()
        args.sdv_ivi_build = None
        args.sdv_media_build = None
        args.sdv_media_target = ""
        args.ip = "1.2.3.4"
        args.dry_run = False
        args.host_trace = True

        captured_output = io.StringIO()
        sys.stdout = captured_output
        try:
            flash.flash(
                args,
                BuildType.NONE,
                BuildType.NONE,
            )
        finally:
            sys.stdout = sys.__stdout__

        expected = self.read_expected_output("test_flash_local_media_host_trace.txt")
        self.assertEqual(captured_output.getvalue(), expected)

    @patch("fetch_utils.zipfile.ZipFile")
    @patch("flash.glob.glob")
    @patch("fetch_utils.glob.glob")
    @patch("flash.tempfile.TemporaryDirectory")
    @patch("flash.subprocess.run")
    @patch("flash.subprocess.check_call")
    @patch("fetch_utils.subprocess.check_call")
    @patch("fetch_utils.shutil.which")
    @patch("os.environ.get")
    @patch("flash.os.path.exists")
    @patch("fetch_utils.os.path.exists")
    def test_flash_ab_ivi_output(
        self,
        mock_fetch_exists,
        mock_flash_exists,
        mock_env_get,
        mock_which,
        mock_fetch_check_call,
        mock_flash_check_call,
        mock_flash_run,
        mock_tempdir,
        mock_fetch_glob,
        mock_flash_glob,
        mock_zip,
    ):
        """
        Verifies the stdout output when fetching and flashing an AB IVI build.

        This test simulates the full flow of flashing an Android Build (AB) ID for the IVI component.
        It mocks the artifact fetching, flasher downloading/unzipping, and the final flash execution.
        It verifies that the output logs correctly reflect the sequence of:
        1. Fetching build artifacts for the IVI target.
        2. Unzipping the flasher.
        3. Executing the QNX flasher tool with the correct arguments.
        """
        mock_tempdir.return_value.__enter__.return_value = "/tmp/ds_toolkit_mock"

        mock_flash_glob.return_value = ["/tmp/ds_toolkit_mock/some-img.zip"]
        mock_fetch_glob.return_value = ["/tmp/ds_toolkit_mock/some-img.zip"]

        mock_zip.return_value.__enter__.return_value.namelist.return_value = ["kernel"]
        mock_flash_exists.return_value = True
        mock_fetch_exists.return_value = True
        mock_env_get.return_value = "/top"
        mock_which.return_value = "/google/data/ro/projects/android/fetch_artifact"

        args = MagicMock()
        args.sdv_ivi_build = "12345"
        args.sdv_media_build = None
        args.sdv_ivi_target = ""
        args.sdv_media_target = ""
        args.ip = "1.2.3.4"
        args.dry_run = False
        args.signed = False

        captured_output = io.StringIO()
        sys.stdout = captured_output
        try:
            flash.flash(args, BuildType.AB_BUILD_ID, BuildType.NONE)
        finally:
            sys.stdout = sys.__stdout__

        expected = self.read_expected_output("test_flash_ab_ivi.txt")
        self.assertEqual(captured_output.getvalue(), expected)

    @patch("fetch_utils.zipfile.ZipFile")
    @patch("flash.glob.glob")
    @patch("fetch_utils.glob.glob")
    @patch("flash.tempfile.TemporaryDirectory")
    @patch("flash.subprocess.run")
    @patch("flash.subprocess.check_call")
    @patch("fetch_utils.subprocess.check_call")
    @patch("fetch_utils.shutil.which")
    @patch("os.environ.get")
    @patch("flash.os.path.exists")
    @patch("fetch_utils.os.path.exists")
    def test_flash_ab_media_output(
        self,
        mock_fetch_exists,
        mock_flash_exists,
        mock_env_get,
        mock_which,
        mock_fetch_check_call,
        mock_flash_check_call,
        mock_flash_run,
        mock_tempdir,
        mock_fetch_glob,
        mock_flash_glob,
        mock_zip,
    ):
        """
        Verifies the stdout output when fetching and flashing an AB Media build.

        This test simulates the full flow of flashing an Android Build (AB) ID for the Media component.
        Similar to the IVI test, it mocks external dependencies and verifies that the output logs
        reflect fetching Media artifacts and executing the flasher for the Media target.
        """
        mock_tempdir.return_value.__enter__.return_value = "/tmp/ds_toolkit_mock"

        mock_flash_glob.return_value = ["/tmp/ds_toolkit_mock/some-img.zip"]
        mock_fetch_glob.return_value = ["/tmp/ds_toolkit_mock/some-img.zip"]

        mock_zip.return_value.__enter__.return_value.namelist.return_value = ["kernel"]
        mock_flash_exists.return_value = True
        mock_fetch_exists.return_value = True
        mock_env_get.return_value = "/top"
        mock_which.return_value = "/google/data/ro/projects/android/fetch_artifact"

        args = MagicMock()
        args.sdv_ivi_build = None
        args.sdv_media_build = "67890"
        args.sdv_ivi_target = ""
        args.sdv_media_target = ""
        args.ip = "1.2.3.4"
        args.dry_run = False
        args.signed = False

        captured_output = io.StringIO()
        sys.stdout = captured_output
        try:
            flash.flash(args, BuildType.NONE, BuildType.AB_BUILD_ID)
        finally:
            sys.stdout = sys.__stdout__

        expected = self.read_expected_output("test_flash_ab_media.txt")
        self.assertEqual(captured_output.getvalue(), expected)

    @patch("flash.glob.glob")
    def test_run_ab_flash_multiple_zips(self, mock_glob):
        """
        Verifies that run_ab_flash prints an error when multiple image zips are found.
        """
        mock_glob.return_value = ["img1-img-v1.zip", "img2-img-v2.zip"]
        captured_output = io.StringIO()
        sys.stdout = captured_output
        try:
            flash.run_ab_flash("1.2.3.4", "/tmp/download", "config.json", "kernel")
        finally:
            sys.stdout = sys.__stdout__

        self.assertIn(
            "Error: Multiple image zips found in /tmp/download. Expecting only 1 matching file.",
            captured_output.getvalue(),
        )

    def test_flash_error_both_output(self):
        """
        Verifies that an error is raised when attempting to flash both IVI and Media simultaneously.

        The flash command currently restricts flashing to one component at a time for hardware devices.
        This test ensures that if both `--sdv_ivi_build` and `--sdv_media_build` are provided,
        the tool prints the appropriate error message and exits with a status code of 1.
        """
        args = MagicMock()
        args.sdv_ivi_build = "12345"
        args.sdv_media_build = "67890"
        args.ip = "1.2.3.4"
        args.dry_run = False

        captured_output = io.StringIO()
        sys.stdout = captured_output
        try:
            with self.assertRaises(SystemExit):
                flash.flash(args, BuildType.AB_BUILD_ID, BuildType.AB_BUILD_ID)
        finally:
            sys.stdout = sys.__stdout__

        expected = self.read_expected_output("test_flash_error_both.txt")
        self.assertEqual(captured_output.getvalue(), expected)

    def test_flash_error_no_ip_output(self):
        """
        Verifies that an error is raised when no IP is provided for flashing.
        """
        args = MagicMock()
        args.sdv_ivi_build = None
        args.sdv_media_build = None
        args.ip = None

        captured_output = io.StringIO()
        sys.stdout = captured_output
        try:
            with self.assertRaises(SystemExit):
                flash.flash(args, BuildType.NONE, BuildType.NONE)
        finally:
            sys.stdout = sys.__stdout__

        expected = self.read_expected_output("test_flash_error_no_ip.txt")
        self.assertEqual(captured_output.getvalue(), expected)

    @patch("fetch_utils.zipfile.ZipFile")
    @patch("fetch_utils.glob.glob")
    @patch("fetch.fetch_build_artifacts")
    @patch("os.makedirs")
    def test_fetch_command_ivi(self, mock_makedirs, mock_fetch, mock_glob, mock_zip):
        """
        Verifies that the fetch command calls the fetch utility with the correct IVI parameters.

        This test checks that when the `fetch` command is invoked for an IVI build,
        it correctly calls the `fetch_build_artifacts` utility function with the
        expected build ID and target directory (`.../sdv_ivi`).
        """
        mock_glob.return_value = ["/tmp/fetch/sdv_ivi/some-img.zip"]
        mock_zip.return_value.__enter__.return_value.namelist.return_value = ["kernel"]
        args = MagicMock()
        args.sdv_ivi_build = "12345"
        args.sdv_media_build = None
        args.sdv_ivi_target = ""
        args.sdv_media_target = ""
        args.driverui_target = "car_apps_gradle-all"
        args.download_dir = "/tmp/fetch"
        args.driverui_build = None
        args.signed = False
        fetch.fetch_command(args, BuildType.AB_BUILD_ID, BuildType.NONE)
        mock_fetch.assert_called_once()
        # Argument index 2 is download_dir
        self.assertTrue(mock_fetch.call_args[0][2].endswith("sdv_ivi"))

    @patch("fetch_utils.zipfile.ZipFile")
    @patch("fetch_utils.glob.glob")
    @patch("fetch_utils.subprocess.check_call")
    @patch("fetch_utils.shutil.which")
    @patch("fetch_utils.os.path.exists")
    @patch("os.makedirs")
    def test_fetch_ab_ivi_output(
        self,
        mock_makedirs,
        mock_exists,
        mock_which,
        mock_check_call,
        mock_glob,
        mock_zip,
    ):
        """
        Verifies the stdout output when fetching artifacts for an AB IVI build.

        This test captures the stdout during a fetch operation for IVI. It checks that
        the output logs show the fetching of the image zip, kernel, and flasher bundle
        for the correct IVI target and build ID.
        """
        mock_glob.return_value = ["/tmp/fetch/sdv_ivi/some-img.zip"]
        mock_zip.return_value.__enter__.return_value.namelist.return_value = ["kernel"]
        mock_which.return_value = "/google/data/ro/projects/android/fetch_artifact"
        mock_exists.return_value = True
        args = MagicMock()
        args.sdv_ivi_build = "12345"
        args.sdv_media_build = None
        args.sdv_ivi_target = ""
        args.sdv_media_target = ""
        args.driverui_target = "car_apps_gradle-all"
        args.download_dir = "/tmp/fetch"
        args.driverui_build = None
        args.signed = False

        captured_output = io.StringIO()
        sys.stdout = captured_output
        try:
            fetch.fetch_command(args, BuildType.AB_BUILD_ID, BuildType.NONE)
        finally:
            sys.stdout = sys.__stdout__

        expected = self.read_expected_output("test_fetch_ab_ivi.txt")
        self.assertEqual(captured_output.getvalue(), expected)

    @patch("fetch_utils.zipfile.ZipFile")
    @patch("fetch_utils.glob.glob")
    @patch("fetch_utils.subprocess.check_call")
    @patch("fetch_utils.shutil.which")
    @patch("fetch_utils.os.path.exists")
    @patch("os.makedirs")
    def test_fetch_ab_media_output(
        self,
        mock_makedirs,
        mock_exists,
        mock_which,
        mock_check_call,
        mock_glob,
        mock_zip,
    ):
        """
        Verifies the stdout output when fetching artifacts for an AB Media build.

        This test captures the stdout during a fetch operation for Media. It checks that
        the output logs show the fetching of the image zip, kernel, and flasher bundle
        for the correct Media target and build ID.
        """
        mock_glob.return_value = ["/tmp/fetch/sdv_media/some-img.zip"]
        mock_zip.return_value.__enter__.return_value.namelist.return_value = ["kernel"]
        mock_which.return_value = "/google/data/ro/projects/android/fetch_artifact"
        mock_exists.return_value = True
        args = MagicMock()
        args.sdv_ivi_build = None
        args.sdv_media_build = "67890"
        args.sdv_ivi_target = ""
        args.sdv_media_target = ""
        args.driverui_target = "car_apps_gradle-all"
        args.download_dir = "/tmp/fetch"
        args.driverui_build = None
        args.signed = False

        captured_output = io.StringIO()
        sys.stdout = captured_output
        try:
            fetch.fetch_command(args, BuildType.NONE, BuildType.AB_BUILD_ID)
        finally:
            sys.stdout = sys.__stdout__

        expected = self.read_expected_output("test_fetch_ab_media.txt")
        self.assertEqual(captured_output.getvalue(), expected)

    @patch("fetch_utils.zipfile.ZipFile")
    @patch("fetch_utils.glob.glob")
    @patch("fetch_utils.subprocess.check_call")
    @patch("fetch_utils.shutil.which")
    @patch("fetch_utils.os.path.exists")
    @patch("os.makedirs")
    def test_fetch_ab_both_output(
        self,
        mock_makedirs,
        mock_exists,
        mock_which,
        mock_check_call,
        mock_glob,
        mock_zip,
    ):
        """
        Verifies the stdout output when fetching artifacts for both IVI and Media AB builds.

        This test ensures that the fetch command can handle requests for both components
        in a single run. It verifies that the output logs show the sequential fetching
        of artifacts for both the IVI and Media targets.
        """
        mock_glob.return_value = ["/tmp/fetch/some-img.zip"]
        mock_zip.return_value.__enter__.return_value.namelist.return_value = ["kernel"]
        mock_which.return_value = "/google/data/ro/projects/android/fetch_artifact"
        mock_exists.return_value = True
        args = MagicMock()
        args.sdv_ivi_build = "12345"
        args.sdv_media_build = "67890"
        args.sdv_ivi_target = ""
        args.sdv_media_target = ""
        args.driverui_target = "car_apps_gradle-all"
        args.download_dir = "/tmp/fetch"
        args.driverui_build = None
        args.signed = False

        captured_output = io.StringIO()
        sys.stdout = captured_output
        try:
            fetch.fetch_command(args, BuildType.AB_BUILD_ID, BuildType.AB_BUILD_ID)
        finally:
            sys.stdout = sys.__stdout__

        expected = self.read_expected_output("test_fetch_ab_both.txt")
        self.assertEqual(captured_output.getvalue(), expected)

    def test_fetch_error_none_output(self):
        """
        Verifies that an error is raised when no build is specified for the fetch command.

        The fetch command requires at least one build ID to be provided. This test
        ensures that if neither `--sdv_ivi_build` nor `--sdv_media_build` are specified,
        the tool prints the appropriate error message and exits with a status code of 1.
        """
        args = MagicMock()
        args.sdv_ivi_build = None
        args.sdv_media_build = None
        args.driverui_build = None

        captured_output = io.StringIO()
        sys.stdout = captured_output
        try:
            with self.assertRaises(SystemExit):
                fetch.fetch_command(
                    args,
                    BuildType.NONE,
                    BuildType.NONE,
                )
        finally:
            sys.stdout = sys.__stdout__

        expected = self.read_expected_output("test_fetch_error_none.txt")
        self.assertEqual(captured_output.getvalue(), expected)

    def test_fetch_error_driverui_and_others(self):
        """
        Verifies that an error is raised when driverui is used with other flags.
        """
        args = MagicMock()
        args.sdv_ivi_build = "12345"
        args.sdv_media_build = None
        args.driverui_build = "12345"
        args.sdv_ivi_target = ""
        args.sdv_media_target = ""

        captured_output = io.StringIO()
        sys.stdout = captured_output
        try:
            with self.assertRaises(SystemExit):
                fetch.fetch_command(
                    args,
                    BuildType.AB_BUILD_ID,
                    BuildType.NONE,
                )
        finally:
            sys.stdout = sys.__stdout__

        expected = self.read_expected_output("test_fetch_error_driverui_and_others.txt")
        self.assertEqual(captured_output.getvalue(), expected)

    @patch("fetch_utils.subprocess.check_call")
    @patch("fetch_utils.shutil.which")
    @patch("fetch_utils.os.path.exists")
    @patch("os.makedirs")
    def test_fetch_driverui_output(
        self,
        mock_makedirs,
        mock_exists,
        mock_which,
        mock_check_call,
    ):
        """
        Verifies the stdout output when fetching DriverUI artifacts.
        """
        mock_which.return_value = "/google/data/ro/projects/android/fetch_artifact"
        mock_exists.return_value = True
        args = MagicMock()
        args.sdv_ivi_build = None
        args.sdv_media_build = None
        args.driverui_build = "54321"
        args.sdv_ivi_target = ""
        args.sdv_media_target = ""
        args.driverui_target = "car_apps_gradle-all"
        args.signed = False
        args.download_dir = "/tmp/fetch"

        captured_output = io.StringIO()
        sys.stdout = captured_output
        try:
            fetch.fetch_command(args, BuildType.NONE, BuildType.NONE)
        finally:
            sys.stdout = sys.__stdout__

        expected = self.read_expected_output("test_fetch_driverui.txt")
        self.assertEqual(captured_output.getvalue(), expected)

    @patch("fetch_utils.subprocess.check_call")
    @patch("fetch_utils.shutil.which")
    @patch("fetch_utils.os.path.exists")
    @patch("os.makedirs")
    def test_fetch_driverui_latest_output(
        self,
        mock_makedirs,
        mock_exists,
        mock_which,
        mock_check_call,
    ):
        """
        Verifies the stdout output when fetching latest DriverUI artifacts.
        """
        mock_which.return_value = "/google/data/ro/projects/android/fetch_artifact"
        mock_exists.return_value = True
        args = MagicMock()
        args.sdv_ivi_build = None
        args.sdv_media_build = None
        args.driverui_build = ""  # Flag present but no value
        args.sdv_ivi_target = ""
        args.sdv_media_target = ""
        args.driverui_target = "car_apps_gradle-all"
        args.signed = False
        args.download_dir = "/tmp/fetch"

        captured_output = io.StringIO()
        sys.stdout = captured_output
        try:
            fetch.fetch_command(args, BuildType.NONE, BuildType.NONE)
        finally:
            sys.stdout = sys.__stdout__

        expected = self.read_expected_output("test_fetch_driverui_latest.txt")
        self.assertEqual(captured_output.getvalue(), expected)

    @patch("fetch.os.replace")
    @patch("fetch.os.path.exists")
    @patch("fetch_utils.subprocess.check_call")
    @patch("fetch_utils.shutil.which")
    @patch("fetch_utils.os.path.exists")
    @patch("os.makedirs")
    @patch("os.environ.get")
    def test_fetch_driverui_signed_output(
        self,
        mock_env_get,
        mock_makedirs,
        mock_fetch_exists,
        mock_which,
        mock_check_call,
        mock_path_exists,
        mock_replace,
    ):
        """
        Verifies the stdout output when fetching signed DriverUI artifacts.
        """
        mock_env_get.side_effect = lambda key, default=None: (
            "/top" if key == "ANDROID_BUILD_TOP" else default
        )
        mock_which.return_value = "/google/data/ro/projects/android/fetch_artifact"
        mock_fetch_exists.return_value = True
        mock_path_exists.return_value = True

        args = MagicMock()
        args.sdv_ivi_build = None
        args.sdv_media_build = None
        args.driverui_build = "54321"
        args.sdv_ivi_target = ""
        args.sdv_media_target = ""
        args.driverui_target = "car_apps_gradle-all"
        args.signed = True
        args.download_dir = "/tmp/fetch"

        captured_output = io.StringIO()
        sys.stdout = captured_output
        try:
            # We need to ensure ANDROID_BUILD_TOP is in os.environ for the test
            with patch.dict(os.environ, {"ANDROID_BUILD_TOP": "/top"}):
                fetch.fetch_command(args, BuildType.NONE, BuildType.NONE)
        finally:
            sys.stdout = sys.__stdout__

        expected = self.read_expected_output("test_fetch_driverui_signed.txt")
        self.assertEqual(captured_output.getvalue(), expected)
        mock_replace.assert_called_once_with(
            "/tmp/fetch/driver-ui-platform-release.apk", "/tmp/fetch/DriverUI.apk"
        )


class TestFetchUtils(unittest.TestCase):
    @patch("fetch_utils.glob.glob")
    @patch("fetch_utils.zipfile.ZipFile")
    def test_extract_kernel_success_kernel(self, mock_zip, mock_glob):
        mock_glob.return_value = ["/tmp/image.zip"]
        mock_zip_instance = mock_zip.return_value.__enter__.return_value
        mock_zip_instance.namelist.return_value = ["kernel", "system.img"]

        kernel_name = fetch_utils.extract_kernel("/tmp")

        self.assertEqual(kernel_name, "kernel")
        mock_zip_instance.extract.assert_called_once_with("kernel", "/tmp")

    @patch("fetch_utils.glob.glob")
    @patch("fetch_utils.zipfile.ZipFile")
    def test_extract_kernel_success_kernel_img(self, mock_zip, mock_glob):
        mock_glob.return_value = ["/tmp/image.zip"]
        mock_zip_instance = mock_zip.return_value.__enter__.return_value
        mock_zip_instance.namelist.return_value = ["kernel.img", "system.img"]

        kernel_name = fetch_utils.extract_kernel("/tmp")

        self.assertEqual(kernel_name, "kernel.img")
        mock_zip_instance.extract.assert_called_once_with("kernel.img", "/tmp")

    @patch("fetch_utils.glob.glob")
    def test_extract_kernel_no_zip(self, mock_glob):
        mock_glob.return_value = []
        with self.assertRaises(SystemExit):
            fetch_utils.extract_kernel("/tmp")

    @patch("fetch_utils.glob.glob")
    @patch("fetch_utils.zipfile.ZipFile")
    def test_extract_kernel_no_kernel_in_zip(self, mock_zip, mock_glob):
        mock_glob.return_value = ["/tmp/image.zip"]
        mock_zip_instance = mock_zip.return_value.__enter__.return_value
        mock_zip_instance.namelist.return_value = ["system.img"]

        with self.assertRaises(SystemExit):
            fetch_utils.extract_kernel("/tmp")

    @patch("fetch_utils.os.path.exists")
    @patch("fetch_utils.zipfile.ZipFile")
    def test_unzip_flasher_success(self, mock_zip, mock_exists):
        mock_exists.return_value = True
        fetch_utils.unzip_flasher("/tmp")
        mock_zip.return_value.__enter__.return_value.extractall.assert_called_once_with(
            "/tmp"
        )

    @patch("fetch_utils.os.path.exists")
    @patch("fetch_utils.zipfile.ZipFile")
    def test_unzip_flasher_not_found(self, mock_zip, mock_exists):
        mock_exists.return_value = False
        # Should print warning and not raise error or call unzip
        fetch_utils.unzip_flasher("/tmp")
        mock_zip.assert_not_called()


class TestIntegration(unittest.TestCase):
    @patch("flash.subprocess.run")
    @patch("os.path.exists")
    @patch("os.environ.get")
    def test_flash_command_generation_dry_run(
        self, mock_env_get, mock_exists, mock_run
    ):
        """
        Verifies that --dry-run flag skips subprocess execution and generates correct command.
        """
        mock_env_get.return_value = "/top"
        mock_exists.return_value = True
        args = MagicMock()
        args.sdv_ivi_build = None
        args.sdv_media_build = None
        args.sdv_media_target = ""
        args.ip = "1.2.3.4"
        args.dry_run = False
        args.dry_run = True

        captured_output = io.StringIO()
        sys.stdout = captured_output
        try:
            flash.flash(
                args,
                BuildType.NONE,
                BuildType.NONE,
            )
        finally:
            sys.stdout = sys.__stdout__

        # Validate that subprocess.run was not called
        mock_run.assert_not_called()
        output = captured_output.getvalue()
        self.assertIn("Executing:", output)
        self.assertIn("Dry run enabled, skipping execution.", output)

    def test_flasher_tool_availability(self):
        """
        Validates that flash.py is executable from the current environment.
        This serves as an integration check to ensure the tool path is correct.
        """
        repo_root = os.environ.get("ANDROID_BUILD_TOP")
        if not repo_root:
            self.skipTest(
                "ANDROID_BUILD_TOP not set, skipping flasher availability test."
            )

        flash_script = os.path.join(
            repo_root, "vendor/google/auto/qnx-tooling/flash/flash.py"
        )
        if not os.path.exists(flash_script):
            self.skipTest(f"Flash script not found at {flash_script}, skipping test.")

        # Run the flasher with --help to verify it's executable
        result = subprocess.run(
            [flash_script, "--help"], capture_output=True, text=True
        )
        self.assertEqual(result.returncode, 0, "flash.py should exit with 0 on --help")
        self.assertIn("usage: flash.py", result.stdout)

    def test_flash_execution_invalid_ip(self):
        """
        Verifies that actual execution with an invalid IP fails as expected.
        """
        repo_root = os.environ.get("ANDROID_BUILD_TOP")
        if not repo_root:
            self.skipTest("ANDROID_BUILD_TOP not set, skipping integration test.")

        # Ensure the script exists so we don't fail early
        flash_script = os.path.join(
            repo_root, "vendor/google/auto/qnx-tooling/flash/flash.py"
        )
        if not os.path.exists(flash_script):
            self.skipTest(f"Flash script not found at {flash_script}, skipping test.")

        args = MagicMock()
        args.sdv_ivi_build = None
        args.sdv_media_build = None
        args.sdv_media_target = ""
        args.ip = "500.500.500.500"
        args.dry_run = False

        captured_output = io.StringIO()
        sys.stdout = captured_output

        # Redirect FD 2 (stderr) to /dev/null to prevent test runner from flagging expected ssh error
        stderr_fd = 2
        saved_stderr_fd = os.dup(stderr_fd)
        t_fd = os.open(os.devnull, os.O_WRONLY)
        os.dup2(t_fd, stderr_fd)

        try:
            with self.assertRaises(SystemExit) as cm:
                flash.flash(
                    args,
                    BuildType.NONE,
                    BuildType.NONE,
                )
            self.assertEqual(cm.exception.code, 1)
        finally:
            sys.stdout = sys.__stdout__
            # Restore stderr
            os.dup2(saved_stderr_fd, stderr_fd)
            os.close(saved_stderr_fd)
            os.close(t_fd)

        output = captured_output.getvalue()
        self.assertIn("Executing:", output)
        self.assertNotIn("Dry run enabled", output)
        self.assertIn("Error: Local flash failed with status", output)


if __name__ == "__main__":
    unittest.main(verbosity=2)
