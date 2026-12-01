#!/usr/bin/env python3
"""Calibrate Computer Vision tasks for Safety Monitor."""

import argparse
import json
import os
import re
from PIL import Image

# pylint: disable=import-error
import numpy as np

# pylint: enable=import-error


# pylint: disable=too-many-positional-arguments
def extract_feature_points(img, x, y, w, h, threshold=30):
    """Extract feature points using Sobel convolution."""
    roi = img.crop((x, y, x + w, y + h)).convert("L")
    data = np.array(roi, dtype=np.float32)
    height, width = data.shape

    if width < 3 or height < 3:
        return []

    # Sobel convolution using numpy slicing
    gx = (
        -data[:-2, :-2]
        + data[:-2, 2:]
        - 2 * data[1:-1, :-2]
        + 2 * data[1:-1, 2:]
        - data[2:, :-2]
        + data[2:, 2:]
    )
    gy = (
        -data[:-2, :-2]
        - 2 * data[:-2, 1:-1]
        - data[:-2, 2:]
        + data[2:, :-2]
        + 2 * data[2:, 1:-1]
        + data[2:, 2:]
    )
    mag = np.sqrt(gx**2 + gy**2)

    # mag array is (height-2) x (width-2)
    # indices in mag (r, c) correspond to (r+1, c+1) in the original ROI
    rows, cols = np.where(mag > threshold)

    points = []
    for r, c in zip(rows, cols):
        points.append({"x": float(c + 1), "y": float(r + 1)})

    return points


# pylint: enable=too-many-positional-arguments


def calculate_avg_rgba(img, x, y, w, h):
    """Calculate the average RGBA values in the specified ROI."""
    roi = img.crop((x, y, x + w, y + h))
    if roi.width == 0 or roi.height == 0:
        return [0, 0, 0, 0]

    pixels = list(roi.getdata())
    sums = [0, 0, 0, 0]
    for p in pixels:
        for i, val in enumerate(p):
            sums[i] += val

    count = len(pixels)
    return [int(round(s / count)) for s in sums]


def main():
    """Main calibration routine."""
    parser = argparse.ArgumentParser(
        description="Calibrate CV tasks from screenshots or artifacts."
    )
    parser.add_argument("--data", required=True, help="Path to data.json")
    parser.add_argument("--on", help="Path to screenshot with all telltales ON")
    parser.add_argument(
        "--off", help="Path to screenshot with all telltales OFF"
    )
    parser.add_argument(
        "--artifacts", help="Path to directory containing telltale icon PNGs"
    )
    parser.add_argument("--output", help="Path to save updated data.json")
    parser.add_argument(
        "--add-missing",
        action="store_true",
        help=(
            "Add ColorCheck to elements missing it if they change between"
            " on/off"
        ),
    )
    args = parser.parse_args()

    if not os.path.exists(args.data):
        print(f"Error: {args.data} not found")
        return

    with open(args.data, "r", encoding="utf-8") as f:
        data = json.load(f)

    img_on = Image.open(args.on).convert("RGBA") if args.on else None
    img_off = Image.open(args.off).convert("RGBA") if args.off else None

    updated_elements = []
    for element in data.get("static_ui_elements", []):
        name = element.get("name", "unknown")
        # Telltale names are often "telltale/abs", artifact is "abs.png"
        artifact_name = name.split("/")[-1]
        x, y = element.get("x"), element.get("y")
        w, h = element.get("width"), element.get("height")
        cv_task = element.get("cv_task")

        # 1. RANSAC Calibration from individual artifacts (Priority)
        if cv_task and "RansacMatch" in cv_task and args.artifacts:
            artifact_path = os.path.join(args.artifacts, f"{artifact_name}.png")
            if os.path.exists(artifact_path):
                print(f"Calibrating RansacMatch for {name} from artifact...")
                img_art = Image.open(artifact_path).convert("RGBA")
                threshold = cv_task["RansacMatch"].get("feature_threshold", 30)
                # For individual artifacts, x,y is 0,0 and we use its own size
                points = extract_feature_points(
                    img_art, 0, 0, img_art.width, img_art.height, threshold
                )

                # Flatten points: [x1, y1, x2, y2, ...]
                flattened_points = []
                for p in points:
                    flattened_points.append(p["x"])
                    flattened_points.append(p["y"])

                cv_task["RansacMatch"]["template_points"] = flattened_points
                print(
                    f"  Extracted {len(points)} feature points (flattened to"
                    f" {len(flattened_points)} floats)."
                )
                updated_elements.append(element)
                continue
            else:
                print(f"Warning: Artifact {artifact_path} not found for {name}")

        # 2. Traditional ON/OFF Calibration
        if not cv_task and not args.add_missing:
            updated_elements.append(element)
            continue

        if not img_on or not img_off:
            if cv_task and "ColorCheck" in cv_task:
                print(
                    f"Warning: Skipping ColorCheck calibration for {name} "
                    "because --on or --off screenshot is missing."
                )
            updated_elements.append(element)
            continue

        avg_on = calculate_avg_rgba(img_on, x, y, w, h)
        avg_off = calculate_avg_rgba(img_off, x, y, w, h)
        diffs = [abs(on - off) for on, off in zip(avg_on[:3], avg_off[:3])]
        max_diff = max(diffs)

        if not cv_task:
            if max_diff > 20:
                print(f"Detected activity for {name}, adding ColorCheck...")
                cv_task = {
                    "ColorCheck": {
                        "expected_rgba": [0, 0, 0, 0],
                        "tolerance": 0,
                    }
                }
                element["cv_task"] = cv_task
            else:
                updated_elements.append(element)
                continue

        if "ColorCheck" in cv_task:
            print(f"Calibrating ColorCheck for {name}...")

            # Suggest new expected_rgba from the "on" screenshot
            cv_task["ColorCheck"]["expected_rgba"] = avg_on

            # Heuristic: set tolerance to 60% of the difference
            suggested_tolerance = max(20, int(round(max_diff * 0.6)))

            print(f"  Avg ON:  {avg_on}")
            print(f"  Avg OFF: {avg_off}")
            print(f"  Diffs:   {diffs}")
            print(
                f"  Suggested Tolerance: {suggested_tolerance} (was"
                f" {cv_task['ColorCheck'].get('tolerance')})"
            )

            cv_task["ColorCheck"]["tolerance"] = suggested_tolerance
            updated_elements.append(element)
        elif "RansacMatch" in cv_task:
            print(f"Calibrating RansacMatch for {name} for artifact...")
            threshold = cv_task["RansacMatch"].get("feature_threshold", 30)
            points = extract_feature_points(img_on, x, y, w, h, threshold)

            # Flatten points: [x1, y1, x2, y2, ...]
            flattened_points = []
            for p in points:
                flattened_points.append(p["x"])
                flattened_points.append(p["y"])

            cv_task["RansacMatch"]["template_points"] = flattened_points
            print(
                f"  Extracted {len(points)} feature points (flattened to"
                f" {len(flattened_points)} floats)."
            )
            updated_elements.append(element)
        else:
            updated_elements.append(element)

    if args.output:
        data["static_ui_elements"] = updated_elements
        # Initial dump to get the structure
        json_str = json.dumps(data, indent=2)

        # Post-process to condense template_points arrays
        def condense(match):
            # Remove all whitespace/newlines from the matched array content
            content = match.group(1)
            condensed = re.sub(r"\s+", " ", content).strip()
            return f'"template_points": [{condensed}]'

        # Match "template_points": [ ... ] capturing content between brackets
        json_str = re.sub(
            r'"template_points":\s*\[(.*?)\s*\]',
            condense,
            json_str,
            flags=re.DOTALL,
        )

        with open(args.output, "w", encoding="utf-8") as f:
            f.write(json_str)
        print(f"\nUpdated config saved to {args.output}")


if __name__ == "__main__":
    main()
