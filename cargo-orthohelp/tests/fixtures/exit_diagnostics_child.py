#!/usr/bin/env python3
"""Scripted child for the exit-diagnostic end-to-end test.

Usage: exit_diagnostics_child.py STATUS [RECORD ...]

Writes each RECORD argument as one line on standard error, leaves standard
output empty, and exits with STATUS. It performs no work of its own, so the
parent test controls the observed status and the complete record list through
its argument vector.
"""

import sys


def main(argv: list[str]) -> int:
    """Write the requested records to stderr and exit with the requested status.

    ``argv[0]`` is the integer exit status and ``argv[1:]`` are the record
    lines. An empty argument vector reports a usage error status.
    """
    if not argv:
        return 2
    status = int(argv[0])
    for record in argv[1:]:
        sys.stderr.write(record + "\n")
    sys.stderr.flush()
    return status


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
