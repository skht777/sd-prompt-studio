#!/usr/bin/env python3
"""catalog.sqlite 生成パイプラインのエントリポイント(M1: スケルトン)。

スキーマは docs/spec-architecture.md §4 を参照。
"""

import argparse
import sys


def main() -> int:
    parser = argparse.ArgumentParser(description="catalog.sqlite を生成する")
    parser.add_argument("--out", default="../data/catalog.sqlite", help="出力先 SQLite パス")
    parser.parse_args()
    print("未実装: M1 後半で tags/aliases/translations の取り込みから実装する", file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())
