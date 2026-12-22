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
    t17, t18 = "https://tickets.example.org/browse/#17", "https://tickets.example.org/browse/#18"
    tickets = call("review", "--base", "main", "--ticket", t17, "--ticket", t18, "--ticket", t17)["tickets"]
    check(tickets["items"] == [t17, t18] and tickets["status"] == "review_required"
          and "acceptance_criteria" in tickets["checks"], "tickets keep fragments, order and dedupe")
    check(call("review", "--base", "HEAD", "--ticket", t17)["tickets"]["items"] == [t17],
          "tickets reported on empty diff")
    check("tickets" not in call("review", "--base", "main"), "no ticket block without --ticket")
    check(call("review", "--base", "main", "--ticket", t17 + ",", fail=True), "comma-joined tickets rejected")
    for bad in ["file:///etc/passwd", "javascript:alert(1)", "https://user:pw@tickets.example.org/1",
                "https:///17", "https://tickets.example.org/a b", "https://tickets.example.org:99999/1",
                "https://tickets.example.org/" + "a" * 2048, "https://[::1/17", "https://[::1]x/17"]:
        proc = subprocess.run([sys.executable, "-I", "-B", str(SCRIPT), "review", "--base", "main", "--ticket", bad],
                              cwd=repo, env=env, capture_output=True, text=True)
        # A crash also exits non-zero, so require the usage error and no traceback.
        check(proc.returncode == 2 and "Invalid --ticket #1" in proc.stderr and "Traceback" not in proc.stderr
              and "pw@" not in proc.stderr + proc.stdout, "unsafe ticket rejected: " + bad[:40])
    check(call("map", "--ticket", t17, fail=True), "tickets only apply to review")
    many = [arg for i in range(11) for arg in ("--ticket", f"https://tickets.example.org/{i}")]
    check(call("review", "--base", "main", *many, fail=True), "ticket count limit")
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
                      for f in ("SKILL.md", "references/evidence.md", "references/security.md",
                                "references/writing.md", "references/tickets.md",
                                "references/projects/floci.md",
                                "scripts/repo_context.py")),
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
    check("security_review" in guide and "project_context" in guide, "standalone review guidance")

    def technologies(result):
        return {row["name"] for row in result["project_context"]["signals"]["items"]}

    repo = tmp / "polyglot"
    init()
    write("web/package.json", json.dumps({
        "name": "express", "description": "Django Redis",
        "dependencies": {"react": "1", "pg": "1"},
        "devDependencies": {"vue": "2"},
        "scripts": {"dev": "echo DO_NOT_EMIT"},
    }))
    write("web/main.tsx", "export const title = 'example'\n")
    write("worker/go.mod", "module example.org/worker\nrequire github.com/gin-gonic/gin v1.0.0\n")
    write("worker/job.go", "package worker\n")
    write("infra/main.tf", "# infrastructure marker\n")
    write("infra/service/Dockerfile", "FROM scratch\n")
    write("docs/README.md", "FastAPI and MySQL are examples only\n")
    write("secrets/package.json", '{"dependencies":{"mongoose":"1"}}')
    write("api/requirements.txt", "# Django\nflask==1\npsycopg[binary]==2\n")
    write("api/app.py", "value = 1\n")
    write("db/Cargo.toml", '[dependencies]\nrusqlite = "1"\n')
    write("db/lib.rs", "pub fn run() {}\n")
    commit("Set up independent components")
    git("switch", "-qc", "update")
    result = call("map")
    context = result["project_context"]
    check({row["name"] for row in context["languages"]} == {"Python", "TypeScript", "Go", "Rust"},
          "languages across modules")
    check(technologies(result) == {"React", "Vue", "PostgreSQL", "Gin", "Terraform", "Container build",
                                   "Flask", "SQLite"}, "framework, store and infra hints exclude prose and secrets")
    check("DO_NOT_EMIT" not in json.dumps(context), "no raw manifest values")
    signals = context["signals"]["items"]
    check(any(s["name"] == "Vue" and s["path"] == "web/package.json"
              and s["evidence"] == "devDependencies" for s in signals), "development dependency attribution")
    check(any(s["name"] == "Flask" and s["line"] == 2 for s in signals), "manifest line evidence")
    check(call("map", "--focus", "worker", "--limit", "1")["project_context"]["signals"]["items"][0]["name"]
          == "Gin", "component focus and output limit")
    check("security_review" not in result and "security_review" not in call("review", "--base", "HEAD"),
          "no review claims on map or empty diff")
    write("web/package.json", '{"dependencies":{"express":"1"}}')
    write("api/requirements.txt", "Django==2\n")
    write("web/yarn.lock", "example lock\n")
    write(".github/workflows/check.yml", "name: check\n")
    commit("Change dependency and automation metadata")
    write("api/requirements.txt", "FastAPI==3\n")
    git("add", "api/requirements.txt")
    write("api/requirements.txt", "redis==4\n")
    branch = call("review", "--base", "main")
    staged = call("review", "--staged")
    work = call("review", "--worktree")
    check("Flask" in technologies(call("trace", "value", "--head", "main"))
          and "Django" in technologies(branch) and "FastAPI" in technologies(staged)
          and "Redis" in technologies(work) and "Redis" not in technologies(staged),
          "historical, branch, staged and worktree manifests stay distinct")
    review = branch["security_review"]
    check(review["status"] == "review_required" and "findings" not in review,
          "review prompts never assert vulnerabilities")
    check("deployment_permissions" in review["checks"] and "dependency_advisories" in review["checks"]
          and review["deployment_changes"]["items"] == [".github/workflows/check.yml"]
          and "web/yarn.lock" in review["dependency_changes"]["items"], "CI and lockfile review prompts")
    check("deployment_permissions" not in staged["security_review"]["checks"],
          "unchanged CI does not appear as a deployment change")
    write("web/yarn.lock", "another version\n")
    git("add", "web/yarn.lock")
    git("commit", "-qm", "Lockfile update", "--only", "--", "web/yarn.lock")
    lock_change = call("review", "--base", "HEAD~1")
    check(lock_change["changed"]["items"] == ["web/yarn.lock"]
          and "dependency_advisories" in lock_change["security_review"]["checks"],
          "lockfile-only change survives source exclusions")
    write("web/package.json", "invalid json")
    check(call("map")["project_context"]["coverage"]["invalid_json"] == 1, "invalid manifest surfaced")
    (repo / "api/requirements.txt").unlink()
    check("FastAPI" not in technologies(call("map")), "deleted manifest excluded from working files")
    repo = tmp / "unknown"
    init()
    write("src/main.custom", "value\n")
    commit("Unrecognized language")
    write("src/main.custom", "new value\n")
    unknown = call("review", "--worktree")
    check(not technologies(unknown) and not unknown["project_context"]["languages"]
          and unknown["security_review"]["checks"] == ["access_control", "data_handling", "input_and_output"],
          "unknown stack keeps baseline controls without assuming a framework")
    write("private/requirements.txt", "Django==1\n")
    (repo / "package.json").symlink_to("private/requirements.txt")
    git("add", "package.json")
    check(not technologies(call("map")), "linked manifests and untracked targets ignored")
    (repo / "private/requirements.txt").unlink()
    for index in range(101):
        write(f"m{index}/package.json", "{}")
    git("add", ".")
    check(call("map")["project_context"]["coverage"]["manifest_skips"] == 1, "manifest scan budget")
    print(count, "checks passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        run_checks(Path(temp))
