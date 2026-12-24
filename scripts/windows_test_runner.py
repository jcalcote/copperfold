"""Give each Windows CI test binary ten minutes, excluding compilation."""

import subprocess
import sys

try:
    result = subprocess.run(sys.argv[1:], timeout=600, check=False)
except subprocess.TimeoutExpired:
    sys.exit(f"Test executable timed out after 10 minutes: {sys.argv[1]}")
sys.exit(result.returncode)
