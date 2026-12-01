#!/usr/bin/env python3
"""Check that new test modules defined in Android.bp are added to TEST_MAPPING."""

import argparse
import json
import os
import re
import subprocess
import sys

EXIT_CODE_FAIL = 1

TEST_MODULE_PATTERNS = [
    re.compile(r'^\s*([a-zA-Z0-9_]+_test(?:_host)?|android_test_helper_app)\s*\{'),
]

def get_commit_message(commit: str) -> str:
    try:
        result = subprocess.run(
            ['git', 'log', '--format=%B', '-n', '1', commit],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            check=True,
        )
        return result.stdout
    except subprocess.CalledProcessError as e:
        print(f'Error getting commit message: {e.stderr}', file=sys.stderr)
        return ''

def get_file_content(commit: str, filepath: str) -> str:
    try:
        result = subprocess.run(
            ['git', 'show', f'{commit}:{filepath}'],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            check=True,
        )
        return result.stdout
    except subprocess.CalledProcessError:
        return ''

def strip_json_comments(text: str) -> str:
    pattern = re.compile(
        r'("(?:\\.|[^"\\])*")|/\*.*?\*/|//[^\r\n]*',
        re.DOTALL
    )
    def replace(match):
        s = match.group(1)
        if s is not None:
            return s
        else:
            return ''
    return pattern.sub(replace, text)

def strip_bp_comments(content: str) -> str:
    content = re.sub(r'/\*.*?\*/', '', content, flags=re.DOTALL)
    content = re.sub(r'//.*', '', content)
    return content

def extract_test_targets_from_content(content: str) -> list[str]:
    content = strip_bp_comments(content)
    test_names = []
    lines = content.splitlines()

    in_test_block = False
    brace_count = 0

    for line in lines:
        line = line.strip()
        if not in_test_block:
            for pattern in TEST_MODULE_PATTERNS:
                if pattern.match(line):
                    in_test_block = True
                    brace_count = line.count('{') - line.count('}')

                    name_match = re.search(r'name:\s*"([^"]+)"', line)
                    if name_match:
                        test_names.append(name_match.group(1))

                    if brace_count <= 0:
                        in_test_block = False
                    break
        else:
            brace_count += line.count('{') - line.count('}')
            name_match = re.search(r'name:\s*"([^"]+)"', line)
            if name_match:
                test_names.append(name_match.group(1))
            if brace_count <= 0:
                in_test_block = False

    return test_names

def find_ancestor_test_mappings(commit: str, bp_filepath: str) -> list[dict]:
    test_mappings = []
    dirname = os.path.dirname(bp_filepath)

    while True:
        mapping_path = os.path.join(dirname, 'TEST_MAPPING') if dirname else 'TEST_MAPPING'
        content = get_file_content(commit, mapping_path)
        if content:
            try:
                mapping_json = json.loads(strip_json_comments(content))
                test_mappings.append(mapping_json)
            except Exception as e:
                print(f'ERROR: Failed to parse TEST_MAPPING at {mapping_path}: {e}', file=sys.stderr)
                sys.exit(EXIT_CODE_FAIL)

        if not dirname:
            break
        parent = os.path.dirname(dirname)
        if parent == dirname:
            break
        dirname = parent

    return test_mappings

def is_test_in_mappings(test_name: str, test_mappings: list[dict]) -> bool:
    for mapping in test_mappings:
        for group_name, tests in mapping.items():
            if not isinstance(tests, list):
                continue
            for test_entry in tests:
                if not isinstance(test_entry, dict):
                    continue
                if test_entry.get('name') == test_name:
                    return True
    return False

def main() -> int:
    parser = argparse.ArgumentParser(
        description='Enforce adding new tests to TEST_MAPPING.'
    )
    parser.add_argument('--commit', required=True, help='Commit hash')
    parser.add_argument('files', nargs='*', help='Modified files')
    args = parser.parse_args()

    commit_msg = get_commit_message(args.commit)
    match = re.search(r'BYPASS_TEST_MAPPING_CHECK\s*=\s*(.+)', commit_msg)
    if match and match.group(1).strip():
        reason = match.group(1).strip()
        print(f'Bypassing TEST_MAPPING check. Reason: {reason}', file=sys.stderr)
        return 0

    modified_bp_files = []
    for f in args.files:
        if f.endswith('Android.bp'):
            modified_bp_files.append(f)

    if not modified_bp_files:
        return 0

    missing_tests = []

    for bp_file in modified_bp_files:
        content_post = get_file_content(args.commit, bp_file)
        content_pre = get_file_content(f'{args.commit}~1', bp_file)

        tests_post = extract_test_targets_from_content(content_post)
        tests_pre = extract_test_targets_from_content(content_pre)

        new_tests = list(set(tests_post) - set(tests_pre))
        if not new_tests:
            continue

        test_mappings = find_ancestor_test_mappings(args.commit, bp_file)
        if not test_mappings:
            for test in new_tests:
                missing_tests.append((bp_file, test, 'No TEST_MAPPING found in path'))
            continue

        for test in new_tests:
            if not is_test_in_mappings(test, test_mappings):
                missing_tests.append((bp_file, test, 'Missing from ancestor TEST_MAPPING files'))

    if missing_tests:
        print(
            'ERROR: New test modules were added but are missing from TEST_MAPPING:',
            file=sys.stderr,
        )
        for bp_file, test, reason in missing_tests:
            print(f'  - Test \"{test}\" defined in {bp_file} ({reason})', file=sys.stderr)
        print(
            'Please add these tests to TEST_MAPPING in this commit.',
            file=sys.stderr,
        )
        return EXIT_CODE_FAIL

    return 0

if __name__ == '__main__':
    sys.exit(main())
