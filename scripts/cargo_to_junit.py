#!/usr/bin/env python3
# Copyright (C) 2026 The Android Open Source Project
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

import json
import sys
import xml.etree.ElementTree as ET


def parse_cargo_json(instream):
  test_cases = []
  suite_stats = {'passed': 0, 'failed': 0, 'ignored': 0, 'total_time': 0.0}

  for line in instream:
    line = line.strip()
    if not line:
      continue
    try:
      event = json.loads(line)
      # We only care about "test" type events that are completed (not started)
      if event.get('type') == 'test':
        name = event.get('name')
        evt = event.get('event')
        exec_time = float(event.get('exec_time', 0.0))

        if evt in ('ok', 'failed', 'ignored'):
          test_cases.append({
              'name': name,
              'status': evt,
              'time': exec_time,
              'stdout': event.get('stdout', ''),
          })
          suite_stats['total_time'] += exec_time
          if evt == 'ok':
            suite_stats['passed'] += 1
            print(f"test {name} ... ok", file=sys.stderr)
          elif evt == 'failed':
            suite_stats['failed'] += 1
            print(f"test {name} ... FAILED", file=sys.stderr)
          elif evt == 'ignored':
            suite_stats['ignored'] += 1
            print(f"test {name} ... ignored", file=sys.stderr)
    except Exception:
      # If it is compile progress or compilation warning, print it directly to stderr
      print(line, file=sys.stderr)

  return test_cases, suite_stats


def generate_junit_xml(test_cases, suite_stats):
  testsuites = ET.Element('testsuites')
  total_tests = len(test_cases)

  testsuite = ET.SubElement(
      testsuites,
      'testsuite',
      name='display_safety_cargo_tests',
      tests=str(total_tests),
      failures=str(suite_stats['failed']),
      errors='0',
      skipped=str(suite_stats['ignored']),
      time=f"{suite_stats['total_time']:.4f}",
  )

  for tc in test_cases:
    name_parts = tc['name'].split('::')
    classname = (
        '::'.join(name_parts[:-1]) if len(name_parts) > 1 else 'display_safety'
    )
    test_name = name_parts[-1]

    testcase = ET.SubElement(
        testsuite,
        'testcase',
        name=test_name,
        classname=classname,
        time=f"{tc['time']:.4f}",
    )

    if tc['status'] == 'failed':
      failure = ET.SubElement(
          testcase,
          'failure',
          message='Test failed',
          type='CargoTestFailure',
      )
      failure.text = tc['stdout']
    elif tc['status'] == 'ignored':
      ET.SubElement(testcase, 'skipped')

  return ET.ElementTree(testsuites)


def main():
  test_cases, suite_stats = parse_cargo_json(sys.stdin)
  tree = generate_junit_xml(test_cases, suite_stats)

  # Write XML to stdout
  ET.indent(tree, space='  ', level=0)
  tree.write(sys.stdout.buffer, encoding='utf-8', xml_declaration=True)

  # Print overall summary to stderr
  status_str = "FAILED" if suite_stats['failed'] > 0 else "ok"
  print(f"\ntest result: {status_str}. {suite_stats['passed']} passed; {suite_stats['failed']} failed; {suite_stats['ignored']} ignored; finished in {suite_stats['total_time']:.2f}s", file=sys.stderr)

  # Exit with non-zero status if any test failed
  if suite_stats['failed'] > 0:
    sys.exit(1)


if __name__ == '__main__':
  main()
