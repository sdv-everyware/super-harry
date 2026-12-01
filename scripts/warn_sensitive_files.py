#!/usr/bin/env python3
"""Warn when sensitive files are modified."""

from collections.abc import Sequence
import os
import sys

# Exit code 77 is used by repohooks to indicate a warning
EXIT_CODE_WARNING = 77

# Set of sensitive configuration files (O(1) lookup)
SENSITIVE_FILES = frozenset({"harry-config.json", "figma-document-ids.json"})
# Tuple of sensitive file extensions (required for endswith)
SENSITIVE_FILES_EXTENSIONS = (".dcf",)


def is_sensitive(filename: str) -> bool:
    """Check if a filename represents a sensitive file."""
    return (
        filename.endswith(SENSITIVE_FILES_EXTENSIONS)
        or filename in SENSITIVE_FILES
    )


def main(argv: Sequence[str] | None = None) -> int:
    """Run the warning check against provided file paths."""
    if argv is None:
        argv = sys.argv[1:]

    warning_triggered = False

    # Iterate over all file paths passed as command line arguments
    for file_path in argv:
        filename = os.path.basename(file_path)
        if is_sensitive(filename):
            print(
                "WARNING: You are modifying a sensitive design or "
                f"configuration file ({file_path}).",
                file=sys.stderr,
            )
            warning_triggered = True

    # If any warning was triggered, print a summary message and return
    # warning code
    if warning_triggered:
        sensitive_items = (
            list(SENSITIVE_FILES_EXTENSIONS) + sorted(SENSITIVE_FILES)
        )
        items_str = (
            ", ".join(sensitive_items[:-1]) + f", or {sensitive_items[-1]}"
        )

        print(
            f"Please ensure that changes to {items_str} are reviewed "
            "carefully and consider impacts to packages/apps/Car/DriverUI "
            "on unbundled car apps branch main-car-apps-dev",
            file=sys.stderr,
        )
        return EXIT_CODE_WARNING

    # Exit cleanly if no sensitive files were modified
    return 0


if __name__ == "__main__":
    sys.exit(main())
