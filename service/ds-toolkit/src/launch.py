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
import argparse
import subprocess
import sys
from config_utils import gen_config, BuildType


def launch(
    args: argparse.Namespace,
    sdv_ivi_build_type: BuildType,
    sdv_media_build_type: BuildType,
):
    """Launches the CVDs using the generated configuration."""
    config_path = gen_config(
        args, sdv_ivi_build_type, sdv_media_build_type, args.output_file
    )
    print(
        f"\nLaunching with sdv_ivi_build: {args.sdv_ivi_build}, sdv_media_build: {args.sdv_media_build}"
    )
    cvd_command = ["cvd", "load", config_path]
    print(f"Executing: {' '.join(cvd_command)}")
    try:
        subprocess.run(cvd_command, check=True)
    except subprocess.CalledProcessError as e:
        print(
            f"Error: Failed to launch CVDs. Command '{' '.join(cvd_command)}' exited with status {e.returncode}."
        )
        sys.exit(1)
