import pathlib
import sys

# Run as `python scripts/outcome_bench ...`: put scripts/ (judge, routing_bench) and its parent on the path.
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent))
from outcome_bench import cli  # noqa: E402

cli.main()
