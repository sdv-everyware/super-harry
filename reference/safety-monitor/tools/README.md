The calibrate_cv.py script is designed to automatically determine the optimal
expected_rgba and tolerance values for the Computer Vision tasks defined in
data.json.

📝 Calibration Strategy The script uses a differential analysis approach: 1.
Reference Comparison: It compares a screenshot with all telltales ON against one
with all telltales OFF. 2. Color Averaging: For each ROI defined in data.json,
it calculates the average RGBA value in both states. 3. Optimal Thresholding: *
Sets expected_rgba to the actual observed color in the "ON" state. * Calculates
the per-channel difference between "ON" and "OFF". * Suggests a tolerance value
using a heuristic (60% of the maximum channel difference), ensuring it's high
enough to handle noise but low enough to reliably distinguish the telltale from
the background. 4. Auto-Discovery: With the --add-missing flag, it can detect
telltales that lack a cv_task but show significant visual change between states
(like telltale/no-seatbelt), and automatically generate a ColorCheck task for
them.

🚀 Execution You can run the script as follows:

1 python3 reference/safety-monitor/tools/calibrate_cv.py \
2 --data service/harry-prebuilt/data/assets/common/artifacts/display-1/data.json
\
3 --on
service/harry-prebuilt/data/assets/common/artifacts/display-1/screenshot_all_on.png
\
4 --off
service/harry-prebuilt/data/assets/common/artifacts/display-1/screenshot_all_off.png
\
5 --add-missing \
6 --output
service/harry-prebuilt/data/assets/common/artifacts/display-1/data_calibrated.json
