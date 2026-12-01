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
import subprocess
import shutil
import tempfile
import zipfile
from constants import DEFAULT_LOCAL_BUILD_DIR, MODES
from config_utils import (
    BuildType,
)
from fetch_utils import fetch_build_artifacts, unzip_flasher, extract_kernel

import glob


def run_local_flash(
    ip: str,
    product_out: str,
    repo_root: str,
    config_file: str,
    dry_run: bool = False,
    host_trace: bool = False,
):
    """Runs the flash script using local build outputs."""
    # Locates the flashing tool within the source tree.
    flash_script = os.path.join(
        repo_root, "vendor/google/auto/qnx-tooling/flash/flash.py"
    )
    if not os.path.exists(flash_script):
        print(f"Error: Flash script not found at {flash_script}")
        return

    flash_cmd = [
        flash_script,
        "--ip",
        ip,
        "--config",
        config_file,
        "--android",
        product_out,
        "--kernel",
        os.path.join(product_out, "kernel"),
        "--ramdisk",
        "--purge-var-log",
        "--no-backup",
    ]
    if host_trace:
        flash_cmd.append("--host-trace")
    print(f"Executing: {' '.join(str(arg) for arg in flash_cmd)}")
    if dry_run:
        print("Dry run enabled, skipping execution.")
        return
    try:
        subprocess.run(flash_cmd, check=True)
    except subprocess.CalledProcessError as e:
        print(f"Error: Local flash failed with status {e.returncode}.")
        sys.exit(1)


def run_ab_flash(
    ip: str,
    download_dir: str,
    config_file: str,
    kernel_name: str,
    dry_run: bool = False,
):
    """Runs the flash script using downloaded AB artifacts."""
    # Find the image zip file among the downloaded artifacts.
    img_zips = glob.glob(os.path.join(download_dir, "*-img-*.zip"))
    if not img_zips:
        print(f"Error: Could not find image zip in {download_dir}")
        return
    if len(img_zips) > 1:
        print(
            f"Error: Multiple image zips found in {download_dir}. Expecting only 1 matching file."
        )
        return
    img_zip = img_zips[0]

    # Locates the flashing tool extracted from the AB flasher bundle.
    flasher_exec = os.path.join(download_dir, "qnx-tooling/flash/sdv-qnx-vm-flasher")
    if not os.path.exists(flasher_exec):
        print(f"Error: Flasher executable not found at {flasher_exec}")
        return

    # Ensure the unzipped tool and its dependencies are executable.
    qnx_tooling_dir = os.path.join(download_dir, "qnx-tooling")
    if dry_run:
        print(f"Dry run: skipping chmod on {qnx_tooling_dir}")
    else:
        try:
            subprocess.run(["chmod", "a+x", "-R", qnx_tooling_dir], check=True)
        except subprocess.CalledProcessError as e:
            print(
                f"Warning: Failed to set executable permissions on {qnx_tooling_dir}. Status {e.returncode}."
            )

    flash_cmd = [
        flasher_exec,
        "-c",
        config_file,
        "--purge-var-log",
        "--no-backup",
        "--ramdisk",
        "--ip",
        ip,
        "--zip",
        os.path.basename(img_zip),
        "--kernel",
        kernel_name,
    ]
    print(f"Executing: {' '.join(str(arg) for arg in flash_cmd)} (in {download_dir})")
    if dry_run:
        print("Dry run enabled, skipping execution.")
        return
    try:
        subprocess.check_call(
            flash_cmd,
            cwd=download_dir,
            stdout=sys.stdout,
            stderr=sys.stderr,
        )
    except subprocess.CalledProcessError as e:
        print(f"Error: AB flash failed with status {e.returncode}.")
        sys.exit(1)


def flash(
    args: argparse.Namespace,
    sdv_ivi_build_type: BuildType,
    sdv_media_build_type: BuildType,
):
    """Main orchestration for flashing components to hardware."""
    # Determine which component to flash based on whether a build type was provided.
    ivi_provided = sdv_ivi_build_type != BuildType.NONE
    media_provided = sdv_media_build_type != BuildType.NONE

    # Hardware flashing is currently restricted to one component at a time.
    if ivi_provided and media_provided:
        print(
            "Error: Please specify only one build to flash (either SDV IVI or SDV Media)."
        )
        sys.exit(1)

    # Default to Media if the user didn't specify either component.
    if not ivi_provided and not media_provided:
        media_provided = True
        sdv_media_build_type = BuildType.DEFAULT_LOCAL_BUILD_DIR

    if not args.ip:
        print("Error: --ip is required for flashing hardware devices.")
        sys.exit(1)

    repo_root = os.environ.get("ANDROID_BUILD_TOP")

    if (
        ivi_provided
        and sdv_ivi_build_type
        in [BuildType.LOCAL_BUILD_DIR, BuildType.DEFAULT_LOCAL_BUILD_DIR]
    ) or (
        media_provided
        and sdv_media_build_type
        in [BuildType.LOCAL_BUILD_DIR, BuildType.DEFAULT_LOCAL_BUILD_DIR]
    ):
        if not repo_root:
            print(
                "Error: $ANDROID_BUILD_TOP is not set, unable to run local flash script."
            )
            sys.exit(1)

    flash_mode_defaults = MODES["FLASH"]

    media_config_file = flash_mode_defaults["SDV_MEDIA"]["CONFIG_FILE"]
    if getattr(args, "enable_mode_test_harness", False) is True:
        media_config_file = flash_mode_defaults["SDV_MEDIA"]["CONFIG_FILE_TEST_HARNESS"]
    elif getattr(args, "enable_mode_dev", False) is True:
        media_config_file = flash_mode_defaults["SDV_MEDIA"]["CONFIG_FILE_DEV"]

    with tempfile.TemporaryDirectory(
        prefix="ds_toolkit_tmp_", dir="."
    ) as temp_download_dir:
        # Handle AB Builds (Fetching and Flashing)
        if ivi_provided and sdv_ivi_build_type == BuildType.AB_BUILD_ID:
            print(
                f"Fetching build id: {args.sdv_ivi_build} for SDV_IVI to flash on {args.ip}"
            )
            target = (
                args.sdv_ivi_target
                if args.sdv_ivi_target
                else flash_mode_defaults["SDV_IVI"]["AB_TARGET"]
            )
            fetch_build_artifacts(args.sdv_ivi_build, target, temp_download_dir)
            kernel_name = extract_kernel(temp_download_dir)
            unzip_flasher(temp_download_dir)
            run_ab_flash(
                args.ip,
                temp_download_dir,
                flash_mode_defaults["SDV_IVI"]["CONFIG_FILE"],
                kernel_name,
                getattr(args, "dry_run", False),
            )

        if media_provided and sdv_media_build_type == BuildType.AB_BUILD_ID:
            print(
                f"Fetching build id: {args.sdv_media_build} for SDV_MEDIA to flash on {args.ip}"
            )
            target = (
                args.sdv_media_target
                if args.sdv_media_target
                else flash_mode_defaults["SDV_MEDIA"]["AB_TARGET"]
            )
            fetch_build_artifacts(args.sdv_media_build, target, temp_download_dir)
            kernel_name = extract_kernel(temp_download_dir)
            unzip_flasher(temp_download_dir)
            run_ab_flash(
                args.ip,
                temp_download_dir,
                media_config_file,
                kernel_name,
                getattr(args, "dry_run", False),
            )

        # Handle Local Builds (Flashing)
        host_trace = getattr(args, "host_trace", False)
        if media_provided:
            if sdv_media_build_type == BuildType.LOCAL_BUILD_DIR:
                print(
                    f"Using build path: {args.sdv_media_build} for SDV_MEDIA to flash on {args.ip}"
                )
                run_local_flash(
                    args.ip,
                    args.sdv_media_build,
                    repo_root,
                    media_config_file,
                    getattr(args, "dry_run", False),
                    host_trace,
                )
            elif sdv_media_build_type == BuildType.DEFAULT_LOCAL_BUILD_DIR:
                product_out = os.path.join(
                    repo_root,
                    "out/target/product",
                    (
                        args.sdv_media_target
                        if args.sdv_media_target
                        else flash_mode_defaults["SDV_MEDIA"]["LOCAL_TARGET"]
                    ),
                )
                print(
                    f"Using default build path: {product_out} for SDV_MEDIA to flash on {args.ip}"
                )
                run_local_flash(
                    args.ip,
                    product_out,
                    repo_root,
                    media_config_file,
                    getattr(args, "dry_run", False),
                    host_trace,
                )
        elif ivi_provided:
            if sdv_ivi_build_type == BuildType.LOCAL_BUILD_DIR:
                print(
                    f"Using build path: {args.sdv_ivi_build} for SDV_IVI to flash on {args.ip}"
                )
                run_local_flash(
                    args.ip,
                    args.sdv_ivi_build,
                    repo_root,
                    flash_mode_defaults["SDV_IVI"]["CONFIG_FILE"],
                    getattr(args, "dry_run", False),
                    host_trace,
                )
            elif sdv_ivi_build_type == BuildType.DEFAULT_LOCAL_BUILD_DIR:
                product_out = os.path.join(
                    repo_root,
                    "out/target/product",
                    (
                        args.sdv_ivi_target
                        if args.sdv_ivi_target
                        else flash_mode_defaults["SDV_IVI"]["LOCAL_TARGET"]
                    ),
                )
                print(
                    f"Using default build path: {product_out} for SDV_IVI to flash on {args.ip}"
                )
                run_local_flash(
                    args.ip,
                    product_out,
                    repo_root,
                    flash_mode_defaults["SDV_IVI"]["CONFIG_FILE"],
                    getattr(args, "dry_run", False),
                    host_trace,
                )
