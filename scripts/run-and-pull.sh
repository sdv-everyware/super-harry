#!/bin/bash
# Script to stop harry, clean artifacts, execute design compiler, and pull outputs.

export ANDROID_SERIAL="${ANDROID_SERIAL:-0.0.0.0:6520}"
DEVICE_BASE_DIR="/data/com.google.sdv.display_safety.har/assets/common/artifacts"

while [[ $# -gt 0 ]]; do
    case $1 in
        -s|--serial) export ANDROID_SERIAL="$2"; shift 2 ;;
        -b|--base-dir) DEVICE_BASE_DIR="$2"; shift 2 ;;
        *) echo "Unknown option: $1"; exit 1 ;;
    esac
done

echo "--- Stopping harry service on target $ANDROID_SERIAL ---"
adb shell stop harry

echo "--- Cleaning previous artifacts on target ---"
adb shell rm -rf "$DEVICE_BASE_DIR/"

echo "--- Cleaning logcat on target ---"
adb logcat -c

echo "--- Running Design Compiler on target ---"
./scripts/run-design-compiler.sh -s "$ANDROID_SERIAL"

echo "--- Saving logcat output ---"
adb logcat -d > compiler_run_logcat.txt

echo "--- Cleaning local artifacts directory ---"
rm -rf artifacts-output/artifacts/

echo "--- Pulling new artifacts locally ---"
mkdir -p artifacts-output
adb pull "$DEVICE_BASE_DIR/" artifacts-output/

# Check if dynamic monitoring flag is enabled
FLAG_STATUS=$(adb -s "$ANDROID_SERIAL" shell aflags list | grep "com.android.car.displaysafety.sm_dynamic_roi_enabled" | awk '{print $2}')
echo "Dynamic Safety Monitoring Flag Status: $FLAG_STATUS"

if [ "$FLAG_STATUS" = "enabled" ]; then
    echo "--- Flag enabled. Running differential CV calibration ---"
    find artifacts-output/artifacts/ -name "data.json" | while read -r data_json; do
        dir_path=$(dirname "$data_json")
        if [ -f "$dir_path/screenshot_all_on.png" ] && [ -f "$dir_path/screenshot_all_off.png" ]; then
            echo "Calibrating $data_json..."
            python3 reference/safety-toolchain/calibration/calibrate_cv.py \
                --data "$data_json" \
                --on "$dir_path/screenshot_all_on.png" \
                --off "$dir_path/screenshot_all_off.png" \
                --add-missing \
                --output "$data_json"

            display_dir=$(basename "$dir_path")
            target_dir="$DEVICE_BASE_DIR/$display_dir"
            echo "Pushing calibrated data.json back to device at $target_dir/data.json"
            adb -s "$ANDROID_SERIAL" push "$data_json" "$target_dir/data.json"
        else
            echo "Warning: Missing screenshots for calibration in $dir_path"
        fi
    done
else
    echo "--- Flag disabled. Skipping calibration ---"
fi
