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
import os
import sys
from config_utils import BuildType, get_build_type
from constants import MODES
from fetch_utils import fetch_build_artifacts, extract_kernel, fetch_driverui


def fetch_command(
    args: argparse.Namespace,
    sdv_ivi_build_type: BuildType,
    sdv_media_build_type: BuildType,
):
    """Fetches artifacts for AB builds."""
    # A component build is considered provided if its deduced BuildType is not NONE.
    ivi_provided = sdv_ivi_build_type != BuildType.NONE
    media_provided = sdv_media_build_type != BuildType.NONE
    driverui_provided = args.driverui_build is not None

    # Fetching only makes sense if at least one component is specified.
    if not ivi_provided and not media_provided and not driverui_provided:
        print("Error: Please specify at least one build to fetch (-ib, -mb, or -db).")
        sys.exit(1)

    # Validate that -db is not used with -ib, -mb, -it, or -mt
    if driverui_provided:
        if (
            ivi_provided
            or media_provided
            or args.sdv_ivi_target
            or args.sdv_media_target
        ):
            print(
                "Error: --driverui_build (-db) cannot be used with -ib, -mb, -it, or -mt."
            )
            sys.exit(1)

    # Validate that the provided identifiers are actually AB build IDs.
    if ivi_provided and sdv_ivi_build_type != BuildType.AB_BUILD_ID:
        print(
            f"Error: SDV_IVI build {args.sdv_ivi_build} is not an AB build ID. Fetch only works for AB builds."
        )
        sys.exit(1)

    if media_provided and sdv_media_build_type != BuildType.AB_BUILD_ID:
        print(
            f"Error: SDV_MEDIA build {args.sdv_media_build} is not an AB build ID. Fetch only works for AB builds."
        )
        sys.exit(1)

    # Handle IVI and Media downloads
    if ivi_provided or media_provided:
        download_dir = args.download_dir if args.download_dir else "."
        os.makedirs(download_dir, exist_ok=True)
        flash_mode_defaults = MODES["FLASH"]

        # We fetch each component into its own subdirectory to keep artifacts organized.
        if ivi_provided:
            ivi_dir = os.path.join(download_dir, "sdv_ivi")
            os.makedirs(ivi_dir, exist_ok=True)
            target = (
                args.sdv_ivi_target
                if args.sdv_ivi_target
                else flash_mode_defaults["SDV_IVI"]["AB_TARGET"]
            )
            fetch_build_artifacts(args.sdv_ivi_build, target, ivi_dir)
            extract_kernel(ivi_dir)

        if media_provided:
            media_dir = os.path.join(download_dir, "sdv_media")
            os.makedirs(media_dir, exist_ok=True)
            target = (
                args.sdv_media_target
                if args.sdv_media_target
                else flash_mode_defaults["SDV_MEDIA"]["AB_TARGET"]
            )
            fetch_build_artifacts(args.sdv_media_build, target, media_dir)
            extract_kernel(media_dir)

    # Handle DriverUI download
    if driverui_provided:
        if args.download_dir:
            driverui_dir = args.download_dir
        elif "ANDROID_BUILD_TOP" in os.environ:
            driverui_dir = os.path.join(
                os.environ["ANDROID_BUILD_TOP"],
                "vendor/auto/embedded/prebuilts/DriverUI",
            )
        else:
            driverui_dir = "."

        os.makedirs(driverui_dir, exist_ok=True)

        driverui_build = args.driverui_build
        # If args.driverui_build is an empty string, it means the flag was passed without a value.
        if driverui_build:
            # Check if value is a valid build id
            if get_build_type(driverui_build) != BuildType.AB_BUILD_ID:
                print(
                    f"Error: DriverUI build {driverui_build} is not a valid AB build ID."
                )
                sys.exit(1)
            fetch_driverui(driverui_build, driverui_dir, args.signed, args.driverui_target)
        else:
            fetch_driverui(None, driverui_dir, args.signed, args.driverui_target)

        # Rename to DriverUI.apk when ANDROID_BUILD_TOP is defined.
        if "ANDROID_BUILD_TOP" in os.environ and args.signed:
            fetched_path = os.path.join(driverui_dir, "driver-ui-platform-release.apk")
            target_path = os.path.join(driverui_dir, "DriverUI.apk")
            if os.path.exists(fetched_path):
                print(f"Renaming {fetched_path} to {target_path}")
                os.replace(fetched_path, target_path)
