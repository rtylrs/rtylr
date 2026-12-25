#!/usr/bin/env python3
"""Fails when a change adds a table or a column only to a schema file that databases already ran.

migrate.sh records each file by name and never runs it again, so an addition to a recorded file
reaches new databases only. It also needs a migration under a new name.

Usage, from the top of the repository: schema_drift.py <base commit> [<commit, HEAD by default>]
"""

import io
import re
import subprocess
import sys
import tarfile

ONION = "services/onion"
REGISTRY = "internal/platform/database/schema_registry.tsv"
# The files migrate.sh finds by itself, without a line in the registry.
MIGRATION = re.compile(r"internal/modules/.*/sql/migration_[^/]*\.sql")
NOT_COLUMNS = set("primary unique key index constraint foreign fulltext spatial check partition".split())
STRING = re.compile(r"""'(?:[^'\\]|''|\\.)*'|"(?:[^"\\]|""|\\.)*\"""", re.S)
COLUMN = r"(?:COLUMN\b\s*)?(?:IF\s+NOT\s+EXISTS\s+)?"
RENAMED = (
    r"\s*RENAME\s+COLUMN\s+`?\w+`?\s+TO\s+`?(\w+)"
    r"|\s*CHANGE\s+(?:COLUMN\s+)?`?\w+`?\s+`?(\w+)"
)


def statements(sql):
    """The SQL without comments and the text of strings, then the SQL that guarded migrations keep there."""
    sql = re.sub(r"/\*.*?\*/", "", re.sub(r"(?m)(^|\s)--.*$", "", sql), flags=re.S)
    found = [STRING.sub("''", sql)]
    for match in STRING.finditer(sql):
        quote = match[0][0]
        text = match[0][1:-1].replace(quote * 2, quote)
        if re.search(r"\b(?:ALTER|CREATE)\s+TABLE\b", text, re.I):
            found += statements(text)
    return found


def parts(sql):
    """What stands between the commas, up to the bracket that closes the list."""
    depth, found = 0, [""]
    for char in sql:
        depth += (char == "(") - (char == ")")
        if depth < 0:
            break
        if char == "," and depth == 0:
            found.append("")
        else:
            found[-1] += char
    return found


def names(definitions):
    """The column that each definition starts with, without keys and constraints."""
    found = (re.match(r"\s*`?(\w+)", definition) for definition in definitions)
    return {name[1].lower() for name in found if name} - NOT_COLUMNS


def created(sql):
    """The columns of each table the statement creates."""
    tables = {}
    for match in re.finditer(r"CREATE\s+TABLE\s+(?:IF\s+NOT\s+EXISTS\s+)?`?(\w+)`?\s*\(", sql, re.I):
        tables.setdefault(match[1].lower(), set()).update(names(parts(sql[match.end():])))
    return tables


def altered(sql):
    """The (table, column) pairs the statement adds."""
    pairs = set()
    for match in re.finditer(r"ALTER\s+TABLE\s+`?(\w+)`?(.*?)(?=;|ALTER\s+TABLE|\Z)", sql, re.I | re.S):
        for clause in parts(match[2]):
            if add := re.match(rf"\s*ADD\s+{COLUMN}(\()?", clause, re.I):
                rest = clause[add.end():]
                columns = names(parts(rest) if add[1] else [rest])
            else:
                renamed = re.match(RENAMED, clause, re.I)
                columns = {next(filter(None, renamed.groups())).lower()} if renamed else set()
            pairs |= {(match[1].lower(), column) for column in columns}
    return pairs


def additions(files):
    """The tables and the (table, column) pairs that these files bring."""
    tables, columns = set(), set()
    for sql in files:
        for statement in statements(sql):
            for table, found in created(statement).items():
                tables.add(table)
                columns |= {(table, name) for name in found}
            columns |= altered(statement)
    return tables, columns


def drift(base, head):
    """What only recorded files add. Both map a recorded file name to its SQL."""
    old_tables, old_columns = additions(base.values())
    tables, columns = additions(sql for name, sql in head.items() if name in base)
    new = [sql for name, sql in head.items() if name not in base]
    new_tables, new_columns = additions(new)
    # Creating a table that exists already does nothing, so that adds no column to it.
    arrives = {(t, c) for t, c in new_columns if t not in old_tables}
    for sql in new:
        for statement in statements(sql):
            arrives |= altered(statement)
    lost_tables = tables - old_tables - new_tables
    lost = columns - old_columns - arrives
    return sorted(lost_tables) + sorted(f"{t}.{c}" for t, c in lost if t not in lost_tables)


def recorded(files):
    """The SQL of each file name that migrate.sh records, from the files by path."""
    units = {path: sql for path, sql in files.items() if MIGRATION.fullmatch(path)}
    for line in files[REGISTRY].splitlines():
        if line.strip() and not line.startswith("#"):
            name, sources = line.split("\t")
            units[name] = "\n\n".join(files[source] for source in sources.strip().split("|"))
    return units


def tracked(commit):
    """The text of every tracked schema file and of the registry at the commit."""
    paths = [f"{ONION}/internal/*.sql", f"{ONION}/{REGISTRY}"]
    archive = subprocess.run(
        ["git", "archive", "--format=tar", commit, "--", *paths],
        check=True,
        capture_output=True,
    ).stdout
    with tarfile.open(fileobj=io.BytesIO(archive)) as tar:
        return {
            entry.name.removeprefix(f"{ONION}/"): tar.extractfile(entry).read().decode("utf-8")
            for entry in tar
            if entry.isfile()
        }


def main():
    base, head = sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else "HEAD"
    lost = drift(recorded(tracked(base)), recorded(tracked(head)))
    if lost:
        print("Added only to files that databases already ran, so existing databases never get them:")
        print("\n".join(f"  {name}" for name in lost))
        print("Add each one in a new migration too: internal/modules/<module>/sql/migration_<date>_<what>.sql")
        return 1
    print("Every table and column added has a migration that will run.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
