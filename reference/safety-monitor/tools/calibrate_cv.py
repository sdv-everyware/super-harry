#!/usr/bin/env python3
"""
Calibrate Computer Vision tasks for Safety Monitor.
"""

import json
import os
import argparse
from PIL import Image

def calculate_avg_rgba(img, x, y, w, h):
    roi = img.crop((x, y, x + w, y + h))
    # Use load() or convert to list to avoid getdata warning if possible,
    # but list(roi.getdata()) is common. Let's use getdata for now but
    # check bounds.
    if roi.width == 0 or roi.height == 0:
        return [0, 0, 0, 0]

    pixels = list(roi.getdata())
    sums = [0, 0, 0, 0]
    for p in pixels:
        for i in range(len(p)):
            sums[i] += p[i]

    count = len(pixels)
    return [int(round(s / count)) for s in sums]

def main():
    parser = argparse.ArgumentParser(description='Calibrate CV tasks from screenshots.')
    parser.add_argument('--data', required=True, help='Path to data.json')
    parser.add_argument('--on', required=True, help='Path to screenshot with all telltales ON')
    parser.add_argument('--off', required=True, help='Path to screenshot with all telltales OFF')
    parser.add_argument('--output', help='Path to save updated data.json')
    parser.add_argument('--add-missing', action='store_true', help='Add ColorCheck to elements missing it if they change between on/off')
    args = parser.parse_args()

    if not os.path.exists(args.data):
        print(f"Error: {args.data} not found")
        return

    with open(args.data, 'r') as f:
        data = json.load(f)

    img_on = Image.open(args.on).convert('RGBA')
    img_off = Image.open(args.off).convert('RGBA')

    updated_elements = []
    for element in data.get('static_ui_elements', []):
        name = element.get('name', 'unknown')
        x, y = element.get('x'), element.get('y')
        w, h = element.get('width'), element.get('height')
        cv_task = element.get('cv_task')

        if not cv_task and not args.add_missing:
            updated_elements.append(element)
            continue

        avg_on = calculate_avg_rgba(img_on, x, y, w, h)
        avg_off = calculate_avg_rgba(img_off, x, y, w, h)
        diffs = [abs(on - off) for on, off in zip(avg_on[:3], avg_off[:3])]
        max_diff = max(diffs)

        if not cv_task:
            if max_diff > 20:
                print(f"Detected activity for {name}, adding ColorCheck...")
                cv_task = {"ColorCheck": {"expected_rgba": [0,0,0,0], "tolerance": 0}}
                element['cv_task'] = cv_task
            else:
                updated_elements.append(element)
                continue

        if 'ColorCheck' not in cv_task:
            updated_elements.append(element)
            continue

        print(f"Calibrating {name}...")

        # Suggest new expected_rgba from the "on" screenshot
        cv_task['ColorCheck']['expected_rgba'] = avg_on

        # Heuristic: set tolerance to 60% of the max difference between ON and OFF
        suggested_tolerance = max(20, int(round(max_diff * 0.6)))

        print(f"  Avg ON:  {avg_on}")
        print(f"  Avg OFF: {avg_off}")
        print(f"  Diffs:   {diffs}")
        print(f"  Suggested Tolerance: {suggested_tolerance} (was {cv_task['ColorCheck'].get('tolerance')})")

        cv_task['ColorCheck']['tolerance'] = suggested_tolerance
        updated_elements.append(element)

    if args.output:
        data['static_ui_elements'] = updated_elements
        with open(args.output, 'w') as f:
            json.dump(data, f, indent=2)
        print(f"\nUpdated config saved to {args.output}")


if __name__ == '__main__':
    main()
