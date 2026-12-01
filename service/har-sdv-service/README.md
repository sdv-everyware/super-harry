*Note: 'lenient' mode does not completely bypass authorization. It still enforces
ACLs and permissions, but grants access if either one permits (and denies if
neither permits). To completely bypass authorization for local testing without
setting up ACL/permission files, you must set the property to 'disabled' or
'false'.*

# Har SDV Service

This module implements the core Har SDV Service Bundle. It connects to SDV Comms
(Service Discovery, RPC, and Data Tunnel) to deliver vehicle data events to the
HMI Adaptive Renderer (HAR) / Harry application.

## Local Testing and Connection Verification

Establishing local connections between HAR and the SDV middleware (such as
during manual testing or running integration tests) is subject to **SELinux**
and **SDV Authorization (Authz)** enforcement. If these are not configured
correctly, local socket and Binder connections will fail.

Follow the instructions below to configure and troubleshoot these connections.

### 1. SDV Authorization (Authz) Setup

SDV enforces access control policies to restrict which packages and VMs can
communicate. The `SdvServiceManagerServer` (Service Discovery Agent) logs these
decisions with the `audit message` tag in logcat.

#### Bypassing Authz for Local Testing (Lenient/Disabled Mode)

For development and quick local testing on `-userdebug` or `-eng` builds, you
can temporarily disable Authz enforcement or put it in lenient mode:

```bash
# Put Authz in lenient mode (violations are logged as warnings, but connections succeed if either ACL or permission allows)
adb shell setprop sdv.authz.enable lenient
# On Android 15 / Legacy IVI, use the vendor property:
adb shell setprop vendor.sdv.authz.enable lenient

# Alternatively, completely disable Authz:
adb shell setprop sdv.authz.enable disabled
# On Android 15 / Legacy IVI:
adb shell setprop vendor.sdv.authz.enable disabled
```

*Note: These properties are reset upon reboot. To set them at boot time on
Cuttlefish, use:*

```bash
cvd create --extra_bootconfig_args="androidboot.sdv.authz.enable=false"
```

#### Enforcing Authz with Policies (Strict Mode)

To test under strict production-like authorization:

1.  **Configure Service Permissions**: Define the authorized clients, servers,
    publishers, and subscribers in the service's `permissions.textproto`
    (located in `permissions_configs/har_sdv_service/permissions.textproto` for
    the APEX, or `/vendor/etc/sdv_authz_acls/` on IVI).
2.  **Configure VM-Level Permissions**: Ensure the VM-level policy (e.g.,
    `allow_all_vm_permissions.textproto` or `<vm_name>.textproto`) allows the
    connection.
3.  **Understand Peer Credentials**: Local socket connections (UDS) and Binder
    transactions authenticate clients using their kernel-provided UID and PID.
    Standalone test binaries running as `root` or `shell` will be blocked unless
    their UIDs are explicitly permitted in the ACL policies.

--------------------------------------------------------------------------------

### 2. SELinux Policy Setup

Local socket and Binder communication between the HAR-SDV service, the test
runner, and the SDV gateway is governed by SELinux.

#### Allowing Gateway Connections

For the Driver UI or camera preview apps to connect to the SDV gateway, their
SELinux domains must be declared as gateway clients. For example, in
`sdv_ds_driverui_app.te`:

```te
# Declare the app domain as an SDV Gateway client
sdv_gateway_client_domain(sdv_ds_driverui_app)
```

Ensure the package name is mapped to the correct domain in `seapp_contexts`:

```text
user=_app isPrivApp=true seinfo=platform name=com.android.car.driverui domain=sdv_ds_driverui_app type=app_data_file levelFrom=all
```

#### Rebuilding and Pushing SELinux Policies

To apply local sepolicy modifications (under `service/ivi/sepolicy/`) to a
running device without a full flash:

1.  Rebuild the policy target:

    ```bash
    m selinux_policy
    ```

2.  Sync the compiled policy to the device using `adevice`:

    ```bash
    adevice update
    ```

3.  Alternatively, for quick debugging on a `-userdebug` or `-eng` build,
    temporarily disable SELinux enforcement:

    ```bash
    adb shell setenforce 0
    ```

--------------------------------------------------------------------------------

### 3. Running Integration Tests

To run the HAR-SDV integration tests:

```bash
# Run the service bundles integration tests
atest har_sdv_service_bundles_integration_tests

# Run the service monitoring tests
atest har_sdv_service_monitoring_test
```

*Tip: If the tests fail due to connection errors, check `logcat` for `audit
message` or `avc: denied` logs to diagnose if Authz or SELinux is blocking the
connection:*

```bash
adb logcat | grep -E "audit message|avc: denied"
```

## License

Copyright 2025 The Android Open Source Project

Licensed under the Apache License, Version 2.0 (the "License"); you may not use
this file except in compliance with the License. You may obtain a copy of the
License at

```
 http://www.apache.org/licenses/LICENSE-2.0
```

Unless required by applicable law or agreed to in writing, software distributed
under the License is distributed on an "AS IS" BASIS, WITHOUT WARRANTIES OR
CONDITIONS OF ANY KIND, either express or implied. See the License for the
specific language governing permissions and limitations under the License.
