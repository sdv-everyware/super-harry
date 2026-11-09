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
import os
import sys
import subprocess
import shutil
import zipfile
import glob


def fetch_build_artifacts(build_id: str, target: str, download_dir: str):
    """Fetches build artifacts using fetch_artifact."""
    fetch_artifact_path = shutil.which("fetch_artifact")
    if not fetch_artifact_path:
        fallback_path = "/google/data/ro/projects/android/fetch_artifact"
        if os.path.exists(fallback_path):
            fetch_artifact_path = fallback_path
        else:
            print(
                "Error: 'fetch_artifact' not found in PATH and not found at fallback location."
            )
            print(f"Fallback location checked: {fallback_path}")
            sys.exit(1)

    # fetch_artifact only supports one pattern at a time, so we call it multiple times
    # to retrieve the image zip and flasher bundle.
    artifacts = [
        "*-img-*.zip",
        "sdv-qnx-vm-flasher/sdv_qnx_vm_flasher_bundle.zip",
    ]

    print(f"Fetching AB build {build_id} artifacts for target {target}...")
    for artifact in artifacts:
        fetch_cmd = [
            fetch_artifact_path,
            "--bid",
            build_id,
            "--target",
            target,
            artifact,
        ]
        print(f"Executing: {' '.join(fetch_cmd)}")
        try:
            subprocess.check_call(
                fetch_cmd,
                cwd=download_dir,
                stdout=sys.stdout,
                stderr=sys.stderr,
            )
        except subprocess.CalledProcessError as e:
            print(
                f"Error: Failed to fetch artifact '{artifact}' for build {build_id}. Status {e.returncode}."
            )
            sys.exit(1)


def extract_kernel(download_dir: str) -> str:
    """Extracts the kernel from the image zip file."""
    img_zips = glob.glob(os.path.join(download_dir, "*-img-*.zip"))
    if not img_zips:
        print(f"Error: Could not find image zip in {download_dir}")
        sys.exit(1)

    img_zip = img_zips[0]
    print(f"  Extracting kernel from: {img_zip}")
    try:
        with zipfile.ZipFile(img_zip, "r") as zip_ref:
            namelist = zip_ref.namelist()
            kernel_file = None
            if "kernel" in namelist:
                kernel_file = "kernel"
            elif "kernel.img" in namelist:
                kernel_file = "kernel.img"

            if kernel_file:
                zip_ref.extract(kernel_file, download_dir)
                return kernel_file
            else:
                print(f"Error: Neither 'kernel' nor 'kernel.img' found in {img_zip}")
                sys.exit(1)
    except zipfile.BadZipFile:
        print(f"Error: {img_zip} is not a valid zip file.")
        sys.exit(1)


def unzip_flasher(download_dir: str):
    """Unzips the flasher bundle in the download directory."""
    flasher_zip = os.path.join(download_dir, "sdv_qnx_vm_flasher_bundle.zip")

    if os.path.exists(flasher_zip):
        print(f"  Unzipping flasher bundle: {flasher_zip}")
        with zipfile.ZipFile(flasher_zip, "r") as zip_ref:
            zip_ref.extractall(download_dir)
    else:
        print(f"Warning: Could not find flasher bundle zip at {flasher_zip}")


def fetch_driverui(build_id: str, download_dir: str, signed: bool = False, target: str = "car_apps_gradle-all"):
    """Fetches the DriverUI apk."""
    fetch_artifact_path = shutil.which("fetch_artifact")
    if not fetch_artifact_path:
        fallback_path = "/google/data/ro/projects/android/fetch_artifact"
        if os.path.exists(fallback_path):
            fetch_artifact_path = fallback_path
        else:
            print(
                "Error: 'fetch_artifact' not found in PATH and not found at fallback location."
            )
            print(f"Fallback location checked: {fallback_path}")
            sys.exit(1)

    apk_name = "driver-ui-platform-release.apk" if signed else "DriverUI.apk"
    fetch_cmd = [fetch_artifact_path]

    if build_id:
        print(f"Fetching {apk_name} for build {build_id} from target {target}...")
        fetch_cmd.extend(["--bid", build_id, "--target", target, apk_name])
    else:
        print(f"Fetching latest {apk_name} from target {target} on main-car-apps-dev...")
        fetch_cmd.extend(
            [
                "--target",
                target,
                apk_name,
                "--latest",
                "--branch",
                "main-car-apps-dev",
            ]
        )

    print(f"Executing: {' '.join(fetch_cmd)}")
    try:
        subprocess.check_call(
            fetch_cmd,
            cwd=download_dir,
            stdout=sys.stdout,
            stderr=sys.stderr,
        )
    except subprocess.CalledProcessError as e:
        print(f"Error: Failed to fetch {apk_name}. Status {e.returncode}.")
        sys.exit(1)
