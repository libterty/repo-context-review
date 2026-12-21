"""Exercise the CLI in isolated Git repositories. Run directly with Python 3.9+."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

SCRIPT = Path(__file__).resolve().parents[1] / "scripts" / "repo_context.py"


def run_checks(tmp):
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    home = tmp / "home"
    home.mkdir()
    env.update(HOME=str(home), GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull)
    count = 0

    def check(value, label):
        nonlocal count
        if not value:
            raise AssertionError(label)
        count += 1
        print("OK", label)

    def git(*args):
        return subprocess.check_output(["git", *args], cwd=repo, env=env)

    def call(*args, script=SCRIPT, fail=False):
        proc = subprocess.run([sys.executable, "-I", "-B", str(script), *args],
                              cwd=repo, env=env, capture_output=True, text=True)
        if fail:
            return proc.returncode != 0
        if proc.returncode:
            raise RuntimeError(proc.stderr)
        return proc.stdout if args[0] == "install" else json.loads(proc.stdout)

    def write(path, content):
        target = repo / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(content, encoding="utf-8")

    def init():
        repo.mkdir()
        git("init", "-q", "-b", "main")
        git("config", "user.name", "Fixture")
        git("config", "user.email", "test@example.org")

    def commit(message):
        git("add", "-A")
        git("commit", "-qm", message)

    repo = tmp / "example"
    init()
    write("orders/pricing.py", "def payable_cents(items):\n    return sum(items)\n")
    write("orders/checkout.py", "from .pricing import payable_cents as due\n\n"
          "def checkout(items, gateway):\n    cents = due(items)\n"
          "    return gateway.charge(amount_cents=cents)\n")
    write("orders/api.py", "from .checkout import checkout\n\ndef submit(request, gateway):\n"
          "    return checkout(request['lines'], gateway)\n")
    write("analytics/report.py", "def payable_cents(total):\n    return total * 100\n\n"
          "def report(total):\n    return payable_cents(total)\n")
    write("docs/adr/004-payment.md", "Order lines and gateway amounts use integer cents.\n")
    write("tests/test_order.py", "from orders.pricing import payable_cents\n\n"
          "def test_empty():\n    assert payable_cents([]) == 0\n")
    commit("Keep payments in cents per ADR 004")
    git("switch", "-qc", "feature")
    write("orders/pricing.py", "def payable_cents(items):\n    return round(sum(items) / 100, 2)\n")
    commit("Normalize pricing amounts")
    write("notes.md", "Unrelated\n")
    git("add", "notes.md")
    with (repo / "orders/api.py").open("a", encoding="utf-8") as out:
        out.write("# local\n")
    before = git("status", "--porcelain")
    data = call("review", "--base", "main")
    check(data["changed"]["items"] == ["orders/pricing.py"], "branch excludes local edits")
    edge = ["orders.checkout.checkout", "orders.pricing.payable_cents", "orders/checkout.py", 4]
    check(edge in data["python_candidates_hop_1"]["items"], "import alias")
    check("orders.api.submit" in str(data["python_candidates_hop_2"]), "two hops")
    check(data["prior_commits_for_changed_paths"] and data["documents"]["total"] == 1, "history and ADR")
    check(call("review", "--staged")["changed"]["items"] == ["notes.md"], "index")
    check(len(call("review", "--worktree")["changed"]["items"]) == 2, "combined worktree")
    check(call("map")["entry_candidates"]["total"] > 0, "entry")
    check(call("trace", "payable_cents", "--head", "main")["other_file_hits"]["total"] > 0, "trace revision")
    check(call("review", "--base", "NOT_A_REF", fail=True), "missing ref")
    check(call("review", "--staged", "--worktree", fail=True), "incompatible scopes")
    check(git("status", "--porcelain") == before, "worktree status preserved")

    repo = tmp / "event example"
    init()
    write("old name.py", "def archived():\n    pass\n")
    write("service.ts", 'export function emitOrder() {\n   publish("order.created", { orderId: 1 })\n}\n')
    write("consumer.py", 'def receive(msg):\n    return msg["orderId"] # order.created\n')
    write(".env.prod", "order.created")
    write("測試 test.txt", "not a match")
    (repo / "link").symlink_to(".env.prod")
    commit("First event")
    git("switch", "-qc", "topic")
    write("service.ts", 'export function emitOrder() {\n   publish("order.created", { order_id: 1 })\n}\n')
    (repo / "old name.py").rename(repo / "renamed.py")
    write("renamed.py", "def active():\n    pass\n")
    commit("Change event field")
    data = call("review", "--base", "main", "--term", "order.created")
    check("archived" in data["terms"] and "active" in data["terms"], "rename and delete")
    check("emitOrder" in data["terms"], "TypeScript declaration")
    check(data["other_file_hits"]["items"] == [["consumer.py", 2, "order.created"]],
          "cross-language event, .env and symlink skipped")
    write("test.py", "def malformed(:\n")
    git("add", "test.py")
    write("test.py", "def fixed():\n    pass\n")
    write("local", "order.created")
    data = call("review", "--staged", "--term", "order.created")
    check(data["coverage"]["python_parse_errors"] == 1, "index content and parser fallback")
    check(call("review", "--worktree")["untracked_count"] == 1, "untracked count")
    check(call("review", "--base", "HEAD")["changed"]["total"] == 0, "empty diff")
    call("install", "user")
    call("install", "project")
    for base in [repo, home]:
        for name in [".agents", ".claude"]:
            dest = base / name / "skills" / "repo-context-review"
            check(all((dest / f).read_bytes() == (SCRIPT.parents[1] / f).read_bytes()
                      for f in ("SKILL.md", "references/evidence.md", "scripts/repo_context.py")),
                  str(dest.relative_to(tmp)))
    check(call("install", "project", fail=True), "no overwrite")
    installed = repo / ".claude/skills/repo-context-review/scripts/repo_context.py"
    check(call("trace", "order.created", script=installed)["other_file_hits"]["total"] == 2, "local adapter")
    standalone = tmp / "repo_context.py"
    shutil.copyfile(SCRIPT, standalone)
    env["HOME"] = str(tmp / "single")
    call("install", "user", script=standalone)
    dest = Path(env["HOME"]) / ".agents/skills/repo-context-review"
    check((dest / "repo_context.py").read_bytes() == standalone.read_bytes(), "single-file install")
    guide = (dest / "SKILL.md").read_text(encoding="utf-8")
    check("Traditional Chinese" in guide and "繁體中文" in (SCRIPT.parents[1] / "SKILL.md").read_text(encoding="utf-8")
          and "先辨識需求" in guide, "bilingual instructions")
    print(count, "checks passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        run_checks(Path(temp))
