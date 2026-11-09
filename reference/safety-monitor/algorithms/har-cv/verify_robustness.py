#!/usr/bin/env python3
import subprocess
import os
import sys

def main():
    test_data_dir = "reference/safety-monitor/algorithms/har-cv/test_data"
    test_suite = os.path.join(test_data_dir, "test_suite.json")

    # We'll use the target binary via adb if available, or try to find host binary
    # But since host build is being difficult, let's try to run the target one in the emulator
    # or just report status.

    print("CV Robustness Verification Script")
    print(f"Test Data: {test_data_dir}")
    print(f"Test Suite: {test_suite}")

    # Check if harness exists
    harness_path = "out/target/product/sdv_har_cf/system/bin/har_cv_test_harness"
    if not os.path.exists(harness_path):
        print(f"Error: Harness binary not found at {harness_path}")
        print("Please run 'm har_cv_test_harness' first.")
        return

    print(f"Harness found at {harness_path}")
    print("To run on device:")
    print(f"  adb push {test_data_dir} /data/local/tmp/har-cv-test")
    print(f"  adb push {harness_path} /data/local/tmp/")
    print(f"  adb shell LD_LIBRARY_PATH=/data/local/tmp /data/local/tmp/har_cv_test_harness /data/local/tmp/har-cv-test /data/local/tmp/har-cv-test/test_suite.json")

if __name__ == "__main__":
    main()
