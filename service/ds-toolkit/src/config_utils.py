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
import json
import os
import re
import sys
from enum import Enum
from datetime import datetime
from constants import (
    SDV_MEDIA_INDEX,
    SDV_IVI_INDEX,
    DEFAULT_LOCAL_BUILD_DIR,
    MODES,
    HBK_INSTANCE1,
    HBK_INSTANCE2,
    HBK_INSTANCE3,
    FACTORY_TRUST,
)


class BuildType(Enum):
    AB_BUILD_ID = 1
    LOCAL_BUILD_DIR = 2
    DEFAULT_LOCAL_BUILD_DIR = 3
    INVALID = 4
    NONE = 5


def get_build_type(arg_value: str | None) -> BuildType:
    """Deduces the BuildType from the provided command-line argument.

    Args:
        arg_value: The argument value provided for the build (e.g., '123', '/path/to/build', or None).

    Returns:
        BuildType.NONE if the argument was omitted (None).
        BuildType.DEFAULT_LOCAL_BUILD_DIR if the argument was passed without a value (empty string).
        BuildType.AB_BUILD_ID if the argument matches an Android Build ID.
        BuildType.LOCAL_BUILD_DIR if the argument matches an existing local path.
        BuildType.INVALID otherwise.
    """
    if arg_value is None:
        return BuildType.NONE
    if not arg_value:
        return BuildType.DEFAULT_LOCAL_BUILD_DIR

    # Regex to match a number or 'P' followed by a number
    pattern = r"^(P?\d+)$"
    if re.fullmatch(pattern, arg_value) is not None:
        return BuildType.AB_BUILD_ID
    elif os.path.exists(arg_value):
        return BuildType.LOCAL_BUILD_DIR
    else:
        return BuildType.INVALID


def load_config_template(script_path: str) -> str:
    """Loads the raw JSON configuration template from ds-multi-cvd-config.json.

    Args:
        script_path: The path to the script or executable.

    Returns:
        The content of the JSON file as a string.

    Raises:
        SystemExit: If the configuration file is not found.
    """
    config_filename = "ds-multi-cvd-config-template.json"
    script_dir = os.path.dirname(os.path.abspath(script_path))

    # 1. Try bundle path (relative to script, e.g. ./res)
    bundle_path = os.path.join(script_dir, "res", config_filename)
    if os.path.exists(bundle_path):
        with open(bundle_path, "r") as f:
            return f.read()

    # 2. Try source path (sibling of script dir, e.g. ../res)
    source_path = os.path.join(script_dir, "..", "res", config_filename)
    if os.path.exists(source_path):
        with open(source_path, "r") as f:
            return f.read()

    # 3. Try source tree path (using $ANDROID_BUILD_TOP) - Fallback
    repo_root = os.environ.get("ANDROID_BUILD_TOP")
    if repo_root:
        sourcetree_path = os.path.join(
            repo_root,
            "packages/services/display_safety/service/ds-toolkit",
            "res",
            config_filename,
        )
        try:
            with open(sourcetree_path, "r") as f:
                return f.read()
        except FileNotFoundError:
            pass

    print(f"Error: Could not find configuration file '{config_filename}'")
    print(f"Checked bundle path: {bundle_path}")
    print(f"Checked source path: {source_path}")
    if repo_root:
        print(f"Checked source tree path: {sourcetree_path}")
    sys.exit(1)


def validate_build_environment(
    sdv_ivi_build_type: BuildType,
    sdv_media_build_type: BuildType,
    repo_root_path: str | None,
) -> None:
    """Validates that necessary environment variables are set for local builds.

    Args:
        sdv_ivi_build_type: The build type for SDV IVI.
        sdv_media_build_type: The build type for SDV Media.
        repo_root_path: The value of the ANDROID_BUILD_TOP environment variable, or None.

    Raises:
        SystemExit: If a required environment variable is not set for a local build.
    """

    if sdv_ivi_build_type == BuildType.DEFAULT_LOCAL_BUILD_DIR and not repo_root_path:
        print(
            "Error: --sdv_ivi_build or -ivi not provided, and $ANDROID_BUILD_TOP is not set, unable to find build. Run --help for more info."
        )
        sys.exit(1)
    if sdv_media_build_type == BuildType.DEFAULT_LOCAL_BUILD_DIR and not repo_root_path:
        print(
            "Error: --sdv_media_build or -sdvm not provided, and $ANDROID_BUILD_TOP is not set, unable to find build. Run --help for more info."
        )
        sys.exit(1)


def update_instance_config(
    config: dict,
    build_type: BuildType,
    build_val: str,
    repo_root_path: str | None,
    instance_index: int,
    ab_target: str,
    local_build_default: str,
    host_tools: str | None = None,
) -> None:
    """Updates the configuration for a single CVD instance based on build type.

    Args:
        config: The loaded configuration dictionary.
        build_type: The BuildType (AB_BUILD_ID or LOCAL_BUILD_DIR) for this instance.
        build_val: The build value provided for the build (e.g., '123', 'P123' or '/path/to/build').
        repo_root_path: The resolved ANDROID_BUILD_TOP path, or None if not applicable.
        instance_index: The index of the instance in the config['instances'] list (0 for media, 1 for IVI).
        ab_target: The target path for the @ab/ build.
        local_build_default: The default for the local build path.
        host_tools: Optional explicit path for host tools directory.
    """
    if build_type == BuildType.AB_BUILD_ID:
        config["instances"][instance_index]["disk"][
            "default_build"
        ] = f"@ab/{build_val}/{ab_target}"
    elif build_type == BuildType.LOCAL_BUILD_DIR:
        if not host_tools:
            if "/target/product/" in build_val:
                out_dir_path = build_val.split("/target/product/")[0]
                config["common"]["host_package"] = os.path.join(
                    out_dir_path, "host", "linux-x86"
                )
            else:
                config["common"]["host_package"] = f"{build_val}"
        config["instances"][instance_index]["disk"]["default_build"] = f"{build_val}"
    elif build_type == BuildType.DEFAULT_LOCAL_BUILD_DIR:
        if not host_tools:
            config["common"]["host_package"] = f"{repo_root_path}/out/host/linux-x86"
        config["instances"][instance_index]["disk"][
            "default_build"
        ] = f"{repo_root_path}/{local_build_default}"
    else:
        # This case is caught by process_build_arg or validate_build_environment,
        # adding "else" as a safeguard
        print(f"Error: Local build path not resolved for instance {instance_index}.")
        sys.exit(1)


def get_extra_bootconfig_args(
    instance_name: str,
    virt_address: int,
    boot_mode: str,
    enable_mode_test_harness: bool = False,
    enable_mode_dev: bool = False,
) -> str:
    """Constructs the extra_bootconfig_args string for an instance."""
    args = [
        f"androidboot.sdv.instance_name={instance_name}",
        f"androidboot.virt.address={virt_address}",
        f"androidboot.sdv.boot_mode={boot_mode}",
    ]
    if instance_name == "instance1":
        if enable_mode_test_harness:
            args.append("androidboot.sdv.harplatform.test_harness=1")
        if enable_mode_dev:
            args.append("androidboot.sdv.har.enable_harry_rw_data=true")

    if boot_mode == "locked":
        args.append("androidboot.sdv.preprovisioned_vvmtruststore=etc")
        args.append(
            f"androidboot.sdv.init_open_dice.sample_file=dice_handover_{instance_name}"
        )

        hbk = ""
        if instance_name == "instance1":
            hbk = HBK_INSTANCE1
        elif instance_name == "instance2":
            hbk = HBK_INSTANCE2
        elif instance_name == "instance3":
            hbk = HBK_INSTANCE3

        if hbk:
            args.append(f"androidboot.sdv.keymint.rpc.hbk={hbk}")
        args.append(f"androidboot.sdv.vvmfactorytrust={FACTORY_TRUST}")
        args.append("androidboot.sdv.ignore_avb_state=true")

    return " ".join(args)


def gen_config(
    args: argparse.Namespace,
    sdv_ivi_build_type: BuildType,
    sdv_media_build_type: BuildType,
    output_file: str | None,
    mode: str = "launch",
    script_path: str | None = None,
) -> str:
    """Generates the configuration file and returns the path.

    Args:
        args: The parsed command-line arguments.
        sdv_ivi_build_type: The build type for SDV IVI.
        sdv_media_build_type: The build type for SDV Media.
        output_file: The path to the output file. If None, a default path is generated.
        mode: Either "launch" or "flash", determining default targets.
        script_path: The path to the script or executable. If None, defaults to sys.argv[0].

    Returns:
        The path to the generated configuration file.
    """
    # Get the script path to locate the configuration file.
    if not script_path:
        script_path = sys.argv[0]

    # Load the raw JSON configuration template.
    json_content_str = load_config_template(script_path)

    # Determine ANDROID_BUILD_TOP for local build validation and path resolution.
    repo_root_path = os.environ.get("ANDROID_BUILD_TOP")

    # If neither build was explicitly specified, default both to local build directory
    # to support launching both VMs from local build outputs.
    if sdv_ivi_build_type == BuildType.NONE and sdv_media_build_type == BuildType.NONE:
        sdv_ivi_build_type = BuildType.DEFAULT_LOCAL_BUILD_DIR
        sdv_media_build_type = BuildType.DEFAULT_LOCAL_BUILD_DIR

    # Validate the build environment, ensuring necessary paths are set.
    validate_build_environment(sdv_ivi_build_type, sdv_media_build_type, repo_root_path)

    # Load the JSON content into a mutable dictionary.
    config = json.loads(json_content_str)

    # Update bootconfig for both instances based on requested boot mode.
    boot_mode = getattr(args, "boot_mode", "unlocked")
    enable_mode_test_harness = getattr(args, "enable_mode_test_harness", False) is True
    enable_mode_dev = getattr(args, "enable_mode_dev", False) is True
    for instance in config.get("instances", []):
        if "boot" not in instance:
            instance["boot"] = {}
        if instance["name"] == "vm0":
            instance["boot"]["extra_bootconfig_args"] = get_extra_bootconfig_args(
                "instance1", 3, boot_mode, enable_mode_test_harness, enable_mode_dev
            )
        elif instance["name"] == "vm1":
            instance["boot"]["extra_bootconfig_args"] = get_extra_bootconfig_args(
                "instance2", 4, boot_mode
            )

    # Select defaults based on the operation mode (launch/CVD vs flash/hardware).
    mode_config = MODES.get(mode.upper(), MODES["LAUNCH"])

    # Determine actual targets for Media instance
    media_ab_target = (
        args.sdv_media_target
        if args.sdv_media_target
        else mode_config["SDV_MEDIA"]["AB_TARGET"]
    )
    media_local_build_default = (
        f"{DEFAULT_LOCAL_BUILD_DIR}/{args.sdv_media_target}"
        if args.sdv_media_target
        else f"{DEFAULT_LOCAL_BUILD_DIR}/{mode_config['SDV_MEDIA']['LOCAL_TARGET']}"
    )

    # Determine actual targets for IVI instance
    ivi_ab_target = (
        args.sdv_ivi_target
        if args.sdv_ivi_target
        else mode_config["SDV_IVI"]["AB_TARGET"]
    )
    ivi_local_build_default = (
        f"{DEFAULT_LOCAL_BUILD_DIR}/{args.sdv_ivi_target}"
        if args.sdv_ivi_target
        else f"{DEFAULT_LOCAL_BUILD_DIR}/{mode_config['SDV_IVI']['LOCAL_TARGET']}"
    )

    # Extract optional host tools argument if provided.
    host_tools = getattr(args, "host_tools", None)

    # Update configuration for Media instance (vm0) only if Media build is provided.
    if sdv_media_build_type != BuildType.NONE:
        update_instance_config(
            config,
            sdv_media_build_type,
            args.sdv_media_build,
            repo_root_path,
            SDV_MEDIA_INDEX,
            media_ab_target,
            media_local_build_default,
            host_tools,
        )

    # Update configuration for IVI instance (vm1) only if IVI build is provided.
    if sdv_ivi_build_type != BuildType.NONE:
        update_instance_config(
            config,
            sdv_ivi_build_type,
            args.sdv_ivi_build,
            repo_root_path,
            SDV_IVI_INDEX,
            ivi_ab_target,
            ivi_local_build_default,
            host_tools,
        )

    # If host tools argument was explicitly provided, ensure it populates host_package
    if host_tools and "common" in config:
        config["common"]["host_package"] = host_tools

    # Dynamically prune unrequested VM instances from the multi-cvd configuration
    # to support single VM launch environments.
    if sdv_ivi_build_type == BuildType.NONE:
        del config["instances"][SDV_IVI_INDEX]
    elif sdv_media_build_type == BuildType.NONE:
        del config["instances"][SDV_MEDIA_INDEX]
        if (
            "graphics" in config["instances"][0]
            and "displays" in config["instances"][0]["graphics"]
        ):
            for display in config["instances"][0]["graphics"]["displays"]:
                if "overlays" in display:
                    del display["overlays"]

    # If both build args are numerical, remove the "common" section.
    if (
        sdv_ivi_build_type == BuildType.AB_BUILD_ID
        and sdv_media_build_type == BuildType.AB_BUILD_ID
    ):
        if "common" in config:
            del config["common"]

    config_str = json.dumps(config, indent=2)

    if not output_file:
        timestamp = datetime.now().strftime("%Y%m%d_%H%M%S")
        output_dir = "/tmp/ds_toolkit"
        os.makedirs(output_dir, exist_ok=True)
        output_file = os.path.join(output_dir, f"config_{timestamp}.json")

    # Write the configuration to the output file.
    with open(output_file, "w") as f:
        f.write(config_str)
    print(f"Successfully generated configuration file at: {output_file}")
    return output_file
