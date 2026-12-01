#!/usr/bin/env python3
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
import sys
import os

# Ensure the directory containing this script is in the search path.
# This allows 'import config_utils' to work regardless of how the script is invoked.
script_dir = os.path.dirname(os.path.abspath(__file__))
if script_dir not in sys.path:
    sys.path.insert(0, script_dir)

from config_utils import gen_config, get_build_type, BuildType
from launch import launch
from flash import flash
from fetch import fetch_command


def create_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Launch multiple CVDs for Display Safety."
    )
    subparsers = parser.add_subparsers(dest="command")

    # Parent parser for common arguments
    parent_parser = argparse.ArgumentParser(add_help=False)
    parent_parser.add_argument(
        "--ip",
        action="store",
        dest="ip",
        required=False,
        default=os.environ.get("DEVICE_IP"),
        help="Device IP address for flashing. Defaults to DEVICE_IP environment variable.",
    )
    parent_parser.add_argument(
        "-o",
        "--output-file",
        action="store",
        dest="output_file",
        required=False,
        help="Path to the output configuration file. If provided for the launch command, the launch will not proceed.",
    )
    parent_parser.add_argument(
        "-mb",
        "--sdv_media_build",
        "--sdv-media-build",
        action="store",
        dest="sdv_media_build",
        required=False,
        default=None,
        help="Build ID or path to the SDV Media build directory. Example: $ANDROID_BUILD_TOP/out/target/product/sdv_har_cf",
    )
    parent_parser.add_argument(
        "-mt",
        "--sdv_media_target",
        "--sdv-media-target",
        action="store",
        dest="sdv_media_target",
        required=False,
        default="",
        help="Target name for the SDV Media build. Example: sdv_media_har_cf-trunk_staging-userdebug",
    )
    parent_parser.add_argument(
        "-ib",
        "--sdv_ivi_build",
        "--sdv-ivi-build",
        action="store",
        dest="sdv_ivi_build",
        required=False,
        default=None,
        help="Build ID or path to the SDV IVI build directory. Example: $ANDROID_BUILD_TOP/out/target/product/sdv_ivi_cf",
    )
    parent_parser.add_argument(
        "-it",
        "--sdv_ivi_target",
        "--sdv-ivi-target",
        action="store",
        dest="sdv_ivi_target",
        required=False,
        default="",
        help="Target name for the SDV IVI build. Example: cluster_cf_x86_64_auto_ds-trunk_staging-userdebug",
    )

    parent_parser.add_argument(
        "-b",
        "--boot-mode",
        "--boot_mode",
        action="store",
        dest="boot_mode",
        choices=["locked", "unlocked"],
        default="unlocked",
        help="SDV Boot Mode. Either locked or unlocked. Default: unlocked.",
    )
    parent_parser.add_argument(
        "--enable-mode-test-harness",
        "--enable_mode_test_harness",
        action="store_true",
        dest="enable_mode_test_harness",
        default=False,
        help="Enable test harness mode for Harry/SDV Media.",
    )
    parent_parser.add_argument(
        "--enable-mode-dev",
        "--enable_mode_dev",
        action="store_true",
        dest="enable_mode_dev",
        default=False,
        help="Enable developer mode (Harry RW data) for Harry/SDV Media.",
    )

    # Parser for host tools argument, allowed only for launch and gen_config
    host_tools_parser = argparse.ArgumentParser(add_help=False)
    host_tools_parser.add_argument(
        "-ht",
        "--host_tools",
        "--host-tools",
        action="store",
        dest="host_tools",
        required=False,
        default=None,
        help="Path to the host tools directory. Allowed only when at least one build is not an AB build.",
    )

    # Launch command
    subparsers.add_parser(
        "launch", help="Launch the CVDs.", parents=[parent_parser, host_tools_parser]
    )

    # Flash command
    flash_parser = subparsers.add_parser(
        "flash", help="Flash the CVDs.", parents=[parent_parser]
    )
    flash_parser.add_argument(
        "--dry-run",
        action="store_true",
        dest="dry_run",
        default=False,
        help="Print the flash command without executing it.",
    )
    flash_parser.add_argument(
        "--host-trace",
        "--host_trace",
        action="store_true",
        dest="host_trace",
        default=False,
        help="Enable host tracing on QNX when flashing.",
    )

    # Fetch command
    fetch_parser = subparsers.add_parser("fetch", help="Fetch artifacts for AB builds.")
    fetch_parser.add_argument(
        "-mb",
        "--sdv_media_build",
        "--sdv-media-build",
        action="store",
        dest="sdv_media_build",
        required=False,
        default=None,
        help="Build ID for the SDV Media build.",
    )
    fetch_parser.add_argument(
        "-mt",
        "--sdv_media_target",
        "--sdv-media-target",
        action="store",
        dest="sdv_media_target",
        required=False,
        default="",
        help="Target name for the SDV Media build.",
    )
    fetch_parser.add_argument(
        "-ib",
        "--sdv_ivi_build",
        "--sdv-ivi-build",
        action="store",
        dest="sdv_ivi_build",
        required=False,
        default=None,
        help="Build ID for the SDV IVI build.",
    )
    fetch_parser.add_argument(
        "-it",
        "--sdv_ivi_target",
        "--sdv-ivi-target",
        action="store",
        dest="sdv_ivi_target",
        required=False,
        default="",
        help="Target name for the SDV IVI build.",
    )
    fetch_parser.add_argument(
        "-d",
        "--dir",
        action="store",
        dest="download_dir",
        required=False,
        default=None,
        help="Directory to download artifacts to. Defaults to current directory.",
    )
    fetch_parser.add_argument(
        "-db",
        "--driverui_build",
        "--driverui-build",
        action="store",
        dest="driverui_build",
        required=False,
        nargs="?",
        const="",
        default=None,
        help="Build ID for the DriverUI build.",
    )
    fetch_parser.add_argument(
        "-dt",
        "--driverui_target",
        "--driverui-target",
        action="store",
        dest="driverui_target",
        required=False,
        default="car_apps_gradle-all",
        help="Target name for the DriverUI build. Default is car_apps_gradle-all.",
    )
    fetch_parser.add_argument(
        "--signed",
        action="store_true",
        dest="signed",
        default=False,
        help="Fetch the signed version of DriverUI (driver-ui-platform-release.apk). Default is false.",
    )
    # Add dummy output_file to fetch_parser to avoid AttributeErrors if common code expects it
    fetch_parser.add_argument(
        "-o",
        "--output-file",
        action="store",
        dest="output_file",
        help=argparse.SUPPRESS,
    )

    # Gen_config command
    gen_config_parser = subparsers.add_parser(
        "gen_config",
        help="Generate the configuration file.",
        parents=[parent_parser, host_tools_parser],
    )
    gen_config_parser.add_argument(
        "--mode",
        dest="mode",
        choices=["launch", "flash"],
        default="launch",
        help="Mode for which to generate the configuration (launch or flash). Defaults to launch.",
    )

    return parser


def main():
    # Parse command-line arguments.
    parser = create_parser()
    args = parser.parse_args()

    if args.command is None:
        parser.print_help()
        sys.exit(1)

    sdv_ivi_build_type = get_build_type(args.sdv_ivi_build)
    sdv_media_build_type = get_build_type(args.sdv_media_build)

    if args.command in ["launch", "gen_config"]:
        if getattr(args, "host_tools", None):
            if (
                sdv_ivi_build_type == BuildType.AB_BUILD_ID
                and sdv_media_build_type == BuildType.AB_BUILD_ID
            ):
                print(
                    "Error: --host_tools is only allowed when at least one build is not an AB build."
                )
                sys.exit(1)

    if args.command == "launch":
        launch(args, sdv_ivi_build_type, sdv_media_build_type)
    elif args.command == "flash":
        flash(args, sdv_ivi_build_type, sdv_media_build_type)
    elif args.command == "fetch":
        fetch_command(args, sdv_ivi_build_type, sdv_media_build_type)
    elif args.command == "gen_config":
        gen_config(
            args,
            sdv_ivi_build_type,
            sdv_media_build_type,
            args.output_file,
            mode=args.mode,
        )


if __name__ == "__main__":
    main()
