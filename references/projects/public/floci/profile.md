# Floci review profile

`repository: https://github.com/floci-io/floci`

Maintained from public reviews on [floci-io/floci](https://github.com/floci-io/floci). Every rule links the review, comment or PR it comes from.

Apply this profile when the reviewed repository is floci-io/floci, or to self-check a Floci change before opening it. It lists what the maintainer and the review bots (Copilot, Greptile, Qodo) have repeatedly asked for. Floci's `AGENTS.md` at the merge base comes first: if it disagrees with a rule here, follow `AGENTS.md` and say so. A rule is a convention to check, not proof of a bug. Report a finding only when the change breaks a rule, cite the rule's link, and keep the evidence standards of the skill. The line of badges under a rule (severity, paths, source) follows the [profile rule format](../../../evidence.md#profile-rules); a rule without one uses the defaults.

## Tests

- **T1** No fixed sleeps in tests (Java `Thread.sleep`, shell `sleep N`). Wait on observable state instead: Awaitility, a marker file, or the first output actually received. ([#10593 review](https://github.com/floci-io/floci/pull/10593#pullrequestreview-6273295610), [#10593 review](https://github.com/floci-io/floci/pull/10593#pullrequestreview-6278849171))
  `source: review`
- **T2** Timeout tests do not wait out a deadline on the wall clock. The component reads time through a `LongSupplier` (as `EmrClusterStorage` does with `nanoTime`) and the test moves the clock past the deadline. ([#10593 review](https://github.com/floci-io/floci/pull/10593#pullrequestreview-6284866643))
  `source: review`
- **T3** One copy of each test helper (`assertProcessGone`, `converseAsync`, `systemProfileArn()`, the stream tests' `write`). Inline copies of the same code call the helper too. ([#10593 review](https://github.com/floci-io/floci/pull/10593#pullrequestreview-6291360124), [#10763 review](https://github.com/floci-io/floci/pull/10763#pullrequestreview-6312860112), [#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866777940), [#10948 comment](https://github.com/floci-io/floci/pull/10948#discussion_r4902704676))
  `source: review`
- **T4** A test fixture writes its state (such as a pid file) before it sends the signal the test waits on. The reverse order races and the test flakes. ([#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866804918))
  `source: review`
- **T5** No new Quarkus test profile, since each one boots another Quarkus app. Fold the settings into `ScopedServiceSettingsProfile`, and make sure they cannot break other tests' startup on Windows. ([#10593 review](https://github.com/floci-io/floci/pull/10593#pullrequestreview-6273295610), [#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4867322487))
  `paths: src/test/**` `source: review`
- **T6** CloudFormation integration tests use `CfnStackWaits.createStack/updateStack/deleteStack/output` and `CfnRequests.cfn` instead of hand-written waits and cleanup. ([#9940 review](https://github.com/floci-io/floci/pull/9940#pullrequestreview-6143771276), [#7718 review](https://github.com/floci-io/floci/pull/7718#pullrequestreview-5822387954), [#8620 review](https://github.com/floci-io/floci/pull/8620#pullrequestreview-5927712043))
  `paths: src/test/**` `source: review`
- **T7** Floci completes a change set inside `CreateChangeSet`, so tests do not poll. Use `CfnStackTestSupport.createUpdateChangeSet` and `replacement`. ([#9940 review](https://github.com/floci-io/floci/pull/9940#pullrequestreview-6144053301))
  `paths: src/test/**` `source: review`
- **T8** Every rejection and rollback order has a test. For example, after one update commits and the next is rejected, rollback must not return to an earlier state. ([#7718 review](https://github.com/floci-io/floci/pull/7718#pullrequestreview-5976784003))
  `source: review`
- **T9** Every accepted bot bug fix comes with a regression test, and the reply names that test. ([#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866777951), [#10948 comment](https://github.com/floci-io/floci/pull/10948#discussion_r4902704679))
  `source: review`
- **T10** When a change touches several operations, new tests pin both what changed and what did not: InvokeModelWithResponseStream now sends `modelTimeoutException`, ConverseStream still sends `modelStreamErrorException`. ([#10948 review](https://github.com/floci-io/floci/pull/10948#pullrequestreview-6320046671))
  `source: review`
- **T11** To assert that an operation left state unchanged, copy the value before the operation. In-memory storage `get` returns the stored object itself, so comparing `created` with the object read afterwards compares it with itself. ([#11403 comment](https://github.com/floci-io/floci/pull/11403#discussion_r4964311928))
  `source: review`
- **T12** Stub a mock once, before background threads start. To change its answer later, let the answer read something like an `AtomicReference`; never call `when(...)` again while another thread uses the mock, because Mockito's `addAnswer` can attach the answer to another thread's call without throwing. A fix for such a flake also fixes neighbouring tests that the same race lets pass for the wrong reason. ([#11478](https://github.com/floci-io/floci/pull/11478))
- **T13** Test strings do not spell `localhost:` or `127.0.0.1:` followed by a port. `ParallelLocksInventoryTest` reads source text only, treats such a string as a test that opens a connection, and fails CI until the class takes `@ResourceLock(ParallelLocks.PORTS)` (#11782's `http://localhost:8080: up`). When the URL is only text, use a host such as `example.com`; add the lock only when the test really connects. ([#11782](https://github.com/floci-io/floci/pull/11782))
  `paths: src/test/**`

## Code style

Maintainers and bots cite Floci's `AGENTS.md` for style.

- **C1** Pattern-matching `instanceof` (`instanceof ObjectNode node`), not `isObject()` followed by a cast. ([#10593 review](https://github.com/floci-io/floci/pull/10593#pullrequestreview-6273295610), [#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866814263))
  `source: review`
- **C2** A deliberately swallowed exception names its variable `ignored`, with a comment saying why that is safe. `catch (IOException e) { return false; }` is not acceptable. ([#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4881940577))
  `source: review`
- **C3** Each piece of logic lives in one place: OS and path checks, Base64 checks, `tool_calls` assembly, error message text, `messages`/`tools` validation. Prefer moving it into an existing class, such as the proxy's `BedrockOpenAiTranslator`. ([#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866777932), [#10763 review](https://github.com/floci-io/floci/pull/10763#pullrequestreview-6301845764), [#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4888289362), [#10948 comment](https://github.com/floci-io/floci/pull/10948#discussion_r4902704660), [#8772 review](https://github.com/floci-io/floci/pull/8772#pullrequestreview-5946081120))
  `source: review`
- **C4** JSON request bodies are parsed with `FAIL_ON_TRAILING_TOKENS`, as `AwsJsonController` does. Trailing garbage after the object returns 400. ([#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4888312531), [#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4888289380))
  `source: review`
- **C5** No em dashes in docs or any other content. Use colons, commas or periods. ([#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4889423319))
  `source: review`
- **C6** Removing the last use of a matcher or helper also removes its import. Checkstyle does not flag unused imports, so check with `grep`. ([#11390](https://github.com/floci-io/floci/pull/11390))

## AWS behaviour and compatibility

- **A1** Validate input against the limits in the AWS docs and return 400 before any side effect such as starting a command or creating a resource: fixed-value fields, numeric ranges, Base64, non-string parameters, empty content, `tool_choice` without tools. ([#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4888312375), [#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4888312482), [#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4888269852), [#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4897009213))
  `source: review`
- **A2** Translation never silently drops a caller-supplied field, such as `messageStop.additionalModelResponseFields`, and never turns a non-string value into an empty one. ([#10593 review](https://github.com/floci-io/floci/pull/10593#pullrequestreview-6273295610), [#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866788461), [#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4888269863))
  `source: review`
- **A3** Each operation uses the exception members from its own model, not another operation's. Javadoc and docs change with it. ([#10948 review](https://github.com/floci-io/floci/pull/10948#pullrequestreview-6319602746))
  `source: review`
- **A4** Behaviour is decided by authoritative data (the model ID, what the control plane stored), not guessed from the request. The `anthropic_version` fallback was removed, and profile ARNs resolve through the control plane. ([#10763 review](https://github.com/floci-io/floci/pull/10763#pullrequestreview-6301845764))
  `source: review`
- **A5** Cancellation and deadline checks run on every path, including the one where a slot is granted immediately. ([#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866804858), [#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866788450))
  `source: review`
- **A6** Floci's design premise (the developer's own command is trusted, use is local) is an accepted reason to decline a bot's resource-exhaustion or information-disclosure suggestion, as long as the thread states it. ([#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866777995), [#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866778059))
  `source: review`
- **A7** A cross-service feature no other backend implements yet, such as applying guardrails, is not required in a single PR. The reply explains that it is a separate cross-service change. ([#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4888289368))
  `source: review`
- **A8** Test a bot's claimed failure path before deciding. Qodo said a nested regex would raise `StackOverflowError` as a 500, but Java 25's `Pattern.compile` turns it into `PatternSyntaxException`; a reply with the measurement was enough. ([#11403 comment](https://github.com/floci-io/floci/pull/11403#discussion_r4964331531))
  `source: review`
- **A9** An "at least one X" existence check matches what is actually stored. If only JSON objects are stored, only objects count; otherwise a wrongly typed value passes the check and is stored as empty. ([#11403 comment](https://github.com/floci-io/floci/pull/11403#discussion_r4964331488))
  `source: review`

## CloudFormation provisioners

- **CF1** Resources an older Floci created as stubs are detected on the next update with `CfnResourceDispatcher.isStub` and created instead. ([#7718 review](https://github.com/floci-io/floci/pull/7718#pullrequestreview-5822387954))
  `source: review`
- **CF2** Required members, types and keys are not restated from the schema by hand. Add the type to `regen_cfn_property_types.py` and go through `CfnPropertyTypes.HandlerReader`; vendor conditional create-only properties with `regen_cfn_create_only.py`. ([#8620 review](https://github.com/floci-io/floci/pull/8620#pullrequestreview-5925458255), [#7718 review](https://github.com/floci-io/floci/pull/7718#pullrequestreview-5822387954))
  `source: review`
- **CF3** Decide replacement with `ctx.changes(...)`, the same data the change set preview uses, not by comparing a copy the provisioner stored. ([#9940 review](https://github.com/floci-io/floci/pull/9940#pullrequestreview-6143771276))
  `source: review`
- **CF4** Validation that belongs to the service, such as numeric ranges, lives in `<Svc>Service` so direct API calls get it too. Report missing members with `CfnPropertyTypes.modelValidation`. ([#9940 review](https://github.com/floci-io/floci/pull/9940#pullrequestreview-6143771276))
  `source: review`
- **CF5** Tag snapshots and rollback bookkeeping use `CfnRollback.putTagSnapshot`/`updateSnapshot`/`snapshotTags`, not hand-written code. Three or more identical cleanup blocks become a shared helper. ([#8772 review](https://github.com/floci-io/floci/pull/8772#pullrequestreview-5946081120), [#8620 review](https://github.com/floci-io/floci/pull/8620#pullrequestreview-5925458255))
  `source: review`
- **CF6** Clearing the snapshot left by the previous update goes at the very start of the provision method. Otherwise a rejected update also rolls back the previous, committed one. ([#7718 review](https://github.com/floci-io/floci/pull/7718#pullrequestreview-5976784003))
  `source: review`
- **CF7** A conflict in the vendored `cfn-property-types.json` is resolved by regenerating it with the make target after a rebase, not by a manual merge. ([#7718 review](https://github.com/floci-io/floci/pull/7718#pullrequestreview-5976784003))
  `source: review`
- **CF8** Use `replay` rollback only when the update really kept the same physical id and the previous properties had no dynamic reference, and prove the post-rollback state with a test. ([#10429 review](https://github.com/floci-io/floci/pull/10429#pullrequestreview-6229158377))
  `source: review`
- **CF9** Who records a replaced resource is set per type in `replacement-policy.tsv`, mostly `engine` (the dispatcher records it). Provisioners no longer call `ReplacementCleanup.record(...)`, and `CfnSchemaCoverageTest` caps the `provisioner` count, which can only shrink. Older branches must follow this. ([#11289](https://github.com/floci-io/floci/pull/11289), [#11367](https://github.com/floci-io/floci/pull/11367))

## Docs and PR descriptions

- **D1** PR description layout the maintainer approved as is: Summary (`Follows #N` or where the scope comes from) with the behaviour as a list, Checked end to end (real tools and versions), numbered Questions for review, AWS Compatibility (cite the AWS docs and say what each test class covers), and a Checklist linking a green CI run. ([#10948](https://github.com/floci-io/floci/pull/10948), [#10764](https://github.com/floci-io/floci/pull/10764))
  `source: review`
- **D2** Open design choices go under Questions for review. When a bot raises the same point, reply that it is question N and left to the maintainer, who answers each question in the review. ([#10948 comment](https://github.com/floci-io/floci/pull/10948#discussion_r4902704687), [#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4888289396))
  `source: review`
- **D3** Out-of-scope work goes in a separate PR, and the maintainer marks it "(follow-up, separate PR)" on approval. When a bot says a requirement is unfinished, reply that the split is deliberate. ([#10593 review](https://github.com/floci-io/floci/pull/10593#pullrequestreview-6292442772), [#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866777925), [#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4888289349))
  `source: review`
- **D4** Docs state limits and assumptions: CORS expose headers, retry differences between old and new SDKs, binding the container to loopback, the Testcontainers default backend. ([#10764 comment](https://github.com/floci-io/floci/pull/10764#discussion_r4888259583), [#10764 comment](https://github.com/floci-io/floci/pull/10764#discussion_r4888259601), [#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866778075), [#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866778080))
  `source: review`
- **D5** When behaviour changes, Javadoc, docs and error tables change to match the code. ([#10948 review](https://github.com/floci-io/floci/pull/10948#pullrequestreview-6319602746))
  `source: review`
- **D6** Examples in docs are actually run. botocore's `max_attempts` counts retries; the example needs `total_max_attempts`. ([#11021 comment](https://github.com/floci-io/floci/pull/11021#discussion_r4907202304))
  `source: review`
- **D7** No AI tool attribution or related HTML comments in the PR description. ([#7718 review](https://github.com/floci-io/floci/pull/7718#pullrequestreview-5976784003))
  `source: review`
- **D8** Link an existing issue with `Closes #N`. Agree on a new feature's scope in an issue first: #10593 followed #9975, #7718 followed #7717. ([#10593 comment](https://github.com/floci-io/floci/pull/10593#issuecomment-7552370340), [#7718 review](https://github.com/floci-io/floci/pull/7718#pullrequestreview-5822387954))
  `source: review`
- **D9** Floci docs stay generic. The cli backend is a protocol any command can implement, so the docs do not pin an adapter version or recommend a tool; that belongs in the adapter's own README. ([#11280](https://github.com/floci-io/floci/pull/11280))
- **D10** A first contribution, or a feature nobody asked for, starts with an issue describing the scope, and the PR uses `Closes #N`. ([#11280](https://github.com/floci-io/floci/pull/11280))

## Process and replies

- **P1** Every bot thread gets a reply: if fixed, the commit sha and the new test name; if not, the reason (the bot then marks it dismissed). ([#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866777932), [#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866777988))
  `source: review`
- **P2** After each maintainer review round, one comment maps every point to its commit and links the CI run. The maintainer checks against it in the next round. ([#10593 comment](https://github.com/floci-io/floci/pull/10593#issuecomment-7574955900), [#10593 comment](https://github.com/floci-io/floci/pull/10593#issuecomment-7607652271))
  `source: review`
- **P3** When `main` moves and the PR conflicts, the maintainer asks for a rebase and a force-push of signed commits. ([#7718 review](https://github.com/floci-io/floci/pull/7718#pullrequestreview-5976784003))
  `source: review`
- **P4** At most 2 open non-draft PRs and 4 in total at a time (PR template checklist). ([#10764](https://github.com/floci-io/floci/pull/10764))
  `source: doc`
- **P5** Fixes during review can be separate `fix(...)`/`test(...)` commits. The repository squash-merges under the PR title, so the title covers the whole scope. ([#10948](https://github.com/floci-io/floci/pull/10948), [#10763](https://github.com/floci-io/floci/pull/10763))
- **P6** Follow-up cleanup of tests or shared code is suggested as a separate PR and does not block the merge. ([#8772 review](https://github.com/floci-io/floci/pull/8772#pullrequestreview-5949169694), [#8620 review](https://github.com/floci-io/floci/pull/8620#pullrequestreview-5927712043))
  `source: review`
- **P7** A follow-up the maintainer asked for on approval goes in its own PR, with the same scope in the title and a body that opens with "Follow-up to #N, as suggested in its review". ([#11342](https://github.com/floci-io/floci/pull/11342), [#11156](https://github.com/floci-io/floci/pull/11156), [#11148](https://github.com/floci-io/floci/pull/11148))
- **P8** A reply to a maintainer review starts by tagging the maintainer. Adding the tag by a later edit may not notify, so post a new comment instead. Keep the reply to 2 or 3 sentences: commit sha, what changed, evidence. ([#11710](https://github.com/floci-io/floci/pull/11710))

## Data sources: who decides behaviour

The maintainer closed three PRs over these rules (#11194, #11214, #11245).

- **S1** IAM tables take generated data only: botocore, the Service Reference, AWS pages vendored by a fetcher, and `MEASURED` (only for types the Service Reference does not list). Any hand-written table, such as `UNCHECKED_OMISSIONS`, is rejected, and a measurement alone is not enough. ([#11194](https://github.com/floci-io/floci/pull/11194), [#11214](https://github.com/floci-io/floci/pull/11214))
  `severity: High` `source: review`
- **S2** A generator rule that reads botocore's pattern but rewrites one row for every namespace at once (`with_id_or_arn_through`) also counts as hand-written. ([#11214](https://github.com/floci-io/floci/pull/11214))
  `severity: High` `source: review`
- **S3** A service does not decide which resource a request acts on. `StoredResourceArns` only answers the question the table asks and does not infer an id's type, and a branch in `BedrockService` does not pick the ARN that Converse acts on. ([#11214](https://github.com/floci-io/floci/pull/11214), [#11245](https://github.com/floci-io/floci/pull/11245))
  `severity: High` `source: review`
- **S4** Existing code on `main` is not a license to copy it. The maintainer called destination-Region expansion the same anti-pattern, not to be extended. ([#11245](https://github.com/floci-io/floci/pull/11245))
  `severity: High` `source: review`
- **S5** Behaviour documented by AWS comes in through a vendored page, as `fetch_bedrock_runtime_required_actions.py` does (#10547), not as a branch in code. ([#11245](https://github.com/floci-io/floci/pull/11245))
  `severity: High` `source: review`
- **S6** An IAM-related PR names the vendored source, or the type eligible for `MEASURED`, that it relies on. If there is none, ask in an issue before writing code. ([#11194](https://github.com/floci-io/floci/pull/11194), [#11214](https://github.com/floci-io/floci/pull/11214), [#11245](https://github.com/floci-io/floci/pull/11245))
  `source: review`
- **S7** For general (non-IAM) API validation, measured cross-field rules may live in service code, pinned by tests. Model constraints (length, pattern, enum, count) are generated from botocore, and their messages always come from `core.common.SmithyValidationErrors` (`lengthOutOfRange`, `pattern`, `validationException`), never from a hand-built Smithy string. ([#11278](https://github.com/floci-io/floci/pull/11278))
- **S8** Duplicate 400 `ValidationException` helpers in one package (`invalid(String)`, `InvokeModelBodies.invalid`, the one inside `BedrockTokenCounter`) become one package-level helper. ([#11278](https://github.com/floci-io/floci/pull/11278))
- **S9** Use the existing shared converter. Booleans go through `JsonBooleanCoercion.named` (SES v2 and KMS already use it); store what Bedrock would store and keep the request as sent. ([#11148](https://github.com/floci-io/floci/pull/11148), [#11155](https://github.com/floci-io/floci/pull/11155))
- **S10** Order the checks by the measured order, and state that order in the PR. ([#11148](https://github.com/floci-io/floci/pull/11148), [#11155](https://github.com/floci-io/floci/pull/11155))
- **S11** One rule, such as a profile's scope, lives in one helper that the control plane, IAM expansion and runtime all call, so they cannot disagree. ([#11156](https://github.com/floci-io/floci/pull/11156))
- **S12** Lookups and validation that can return 400 run before the stream starts, so the error goes out before any bytes. ([#11156](https://github.com/floci-io/floci/pull/11156))
- **S13** A new field appears only where it applies (only an application profile ARN carries `profileModelIds`), and existing commands are not affected at all. ([#11149](https://github.com/floci-io/floci/pull/11149))
- **S14** A feature behaves the same across backends where possible. If the cli backend adds a header, the stub sends the same header from its fake data. ([#11342](https://github.com/floci-io/floci/pull/11342))
- **S15** Error formats are not uniform within one service: some Bedrock over-limit lists echo the whole list and some do not. Decide whether to write the value per shape or list, not per check. Check AWS's evaluation suite first (https://github.com/aws/aws-emulator-evaluation-suite, where `behavioral/<service>/` records real AWS responses) as evidence besides measurement. ([#11462](https://github.com/floci-io/floci/pull/11462))
- **S16** A new option on a shared helper defaults to unchanged behaviour for existing callers (`StructureText.quotes` defaults to true, so EventBridge V2 is unaffected), pinned by a simple lambda test. Key the option on the list's own shape name, not the element's, so two structurally identical lists can be decided separately. ([#11473](https://github.com/floci-io/floci/pull/11473))

## Implementing AWS behaviour

Lessons from the guardrail series (#11574, #11710, #11576, #11782, #11791, #11924). Read this section before reviewing any change that claims to follow AWS behaviour.

- **G1** Before writing any error path or response field, grep the evaluation suite's `wire/<service>/*.json` (verbatim request and response records) as well as `behavioral/`, and match each record. #11574 took extra rounds because only `behavioral/` was read and the rest was guessed: path check order (identifier before version), the `INVALID_GUARDRAIL_ID` message, `No action.`, `output`, `blockedResponse`, free regex units. The maintainer corrected each one from `wire/`. ([#11574 review](https://github.com/floci-io/floci/pull/11574#pullrequestreview-6428003120), [#11574 review](https://github.com/floci-io/floci/pull/11574#pullrequestreview-6430259212))
  `source: review`
- **G2** Model constraints (union, pattern, length, enum) are not restated by hand, and no error message without a source, such as an invented "Member must have exactly one member set". If the generator lacks a feature, add an opt-in to it (`union=True` in `request_shapes.py`) and use the API Reference wording. ([#11574 comment](https://github.com/floci-io/floci/pull/11574#issuecomment-7868989650))
  `source: review`
- **G3** Look for an existing shared component before writing one: `core.common.DeadlineCharSequence` (regex backtracking guard), `RequestConstraintCheck.StandardMessages` (extend it to change one method instead of forwarding all of it), the `core.common` event stream encoder and decoder. A new class that duplicates one will be sent back to merge. ([#11574 review](https://github.com/floci-io/floci/pull/11574#pullrequestreview-6423382894), [#11574 review](https://github.com/floci-io/floci/pull/11574#pullrequestreview-6426520765))
  `source: review`
- **G4** Test fixtures exist once too. A new test that builds a guardrail or writes a policy first looks for an existing builder (`BedrockEnforcedGuardrailFixtures`), moves duplicates into the shared fixture and switches the original tests to it, including copies the maintainer did not name. ([#11710 review](https://github.com/floci-io/floci/pull/11710#pullrequestreview-6434711916), [#11710 review](https://github.com/floci-io/floci/pull/11710#pullrequestreview-6439150703))
  `source: review`
- **G5** Implement only recorded behaviour. For an unrecorded case, such as an INPUT without a grounding source or query, do not guess a rejection. Docs keep what AWS was recorded doing apart from Floci's own choices, and never state the unrecorded as fact. ([#11574 review](https://github.com/floci-io/floci/pull/11574#pullrequestreview-6430259212), [#11710](https://github.com/floci-io/floci/pull/11710))
  `source: review`
- **G6** When a change affects existing users (a previously ignored `guardrailConfig` starts being applied), keep any switch a tracker or issue promised. #11576 first removed `guardrails.enabled`; Qodo noted that #11264 promised "behind a flag that is off by default", and the flag came back, off by default. Ask the maintainer before changing such a promise, and test the switched-off path. ([#11576](https://github.com/floci-io/floci/pull/11576))
  `source: review`
- **G7** Masking (ANONYMIZE) is not blocking. ApplyGuardrail returns `GUARDRAIL_INTERVENED` for both, told apart by `blockedResponse`. With masked input, the model answers the masked text; the masked question is not the answer. ([#11576](https://github.com/floci-io/floci/pull/11576))
- **G8** Resource existence and request shape are checked before calling the backend, whether or not the input has text: image-only input is rejected first too. Once a streaming HTTP 200 is sent, later errors become an event stream exception frame, never a cut stream. ([#11576](https://github.com/floci-io/floci/pull/11576))
- **G9** When a stream fails before its checks complete, send only the exception, never unchecked content. Tests cover a restricted text delta followed by the exception, not only `messageStart` followed by the exception. ([#11576](https://github.com/floci-io/floci/pull/11576))
- **G10** A new feature that meets a rejection rule from an earlier PR accounts for it. Once #11710 rejects OUTPUT without a grounding source, the Converse output check carries the input's `grounding_source`/`query`, and without them rejects before calling the model, not with a 400 after the model has run. ([#11576](https://github.com/floci-io/floci/pull/11576))
- **G11** A fix must not make previously handled input worse. To stop URL credentials leaking, #11782 first allowed only listed characters after the host, and URLs followed by a backtick, a full-width period, a no-break space, a dash or a Markdown link stopped being masked. A reviewer called it a nit and the docs described it; the maintainer still asked to go back to refusing only `@` or a non-port `:`. A regression is fixed even when documented, and tests pin the inputs that used to work. ([#11782](https://github.com/floci-io/floci/pull/11782))
  `source: review`
- **G12** An AWS prerequisites list is enough evidence on its own. `bedrock:GetGuardrail` and `bedrock:RenderPrompt` appear only in the inference prerequisites, not in the Service Reference, and the maintainer still asked for both to be checked. Do not leave a documented permission to the maintainer because the Service Reference omits it. ([#11791](https://github.com/floci-io/floci/pull/11791))
  `source: review`
- **G13** Behaviour that spans operations, such as a guardrail, lives in the service around the backend call, as Converse does, and backends do not know about it. #11924 first added guardrail overloads to `BedrockBackend` and copied both InvokeModel paths into `CliBackend`; the maintainer asked for `CliBackend` to expose only its body translation, and the service to translate, wrap the call with `ConverseGuardrail`, and translate back. Before adding such behaviour, check which layer the neighbouring operation puts it in. ([#11924](https://github.com/floci-io/floci/pull/11924))
  `source: review`
- **G14** An answer the guardrail writes itself: a blocked answer drops tool calls and ends with `end_turn` (`stop` for OpenAI); a masked answer keeps the model's stop reason and tool calls. #11924's blocked stream kept `tool_use` with no tool block, which breaks the client's next step. When a change rewrites the answer's content, check its stop reason with it. ([#11924](https://github.com/floci-io/floci/pull/11924))
- **G15** When the user guide and recorded behaviour disagree, or neither records a case, the change rests on a measurement against AWS, not on one side. #11924's user guide says a request without `amazon-bedrock-guardrailConfig` fails, while recorded calls were answered; AWS accepted it and checked the whole prompt. Tag stripping, ignored tags of another suffix and the `tagSuffix` pattern were also known only from measurement. A review asks for the measurement when a change picks a side without one; PRs and docs state the measured behaviour, never account or resource identifiers. ([#11924](https://github.com/floci-io/floci/pull/11924))
- **G16** A stream that already holds the whole answer for a check does not copy it again downstream: complete frames are forwarded as they arrive (`AwsEventStreamDecoder.messages`), and leftover bytes at the end fail as a truncated stream instead of being dropped. ([#11924](https://github.com/floci-io/floci/pull/11924))

# Floci 審查慣例

`repository: https://github.com/floci-io/floci`

審查 floci-io/floci 的變更，或開 Floci PR 之前自我檢查時套用這份清單。內容整理自 maintainer 和 review bot（Copilot、Greptile、Qodo）反覆要求的事，每條都附來源連結，維護依據是 [floci-io/floci](https://github.com/floci-io/floci) 上公開的 review。merge base 上的 `AGENTS.md` 優先：跟這裡的規則衝突時照 `AGENTS.md`，並在報告中註明。規則是要檢查的慣例，不是 bug 的證據。只有變更真的違反某條規則才列為 finding，附上該條連結，查證標準照本 skill 的要求。規則下方那行標籤（severity、paths、source）的寫法見[設定檔規則格式](../../../evidence.md#設定檔規則)；沒有這一行的規則套用預設值。

## 測試

- **T1** 測試不用固定 sleep（Java 的 `Thread.sleep`、shell 的 `sleep N` 都算），改等看得到的狀態：Awaitility、marker 檔，或對方真的收到第一筆輸出。（[#10593 review](https://github.com/floci-io/floci/pull/10593#pullrequestreview-6273295610)、[#10593 review](https://github.com/floci-io/floci/pull/10593#pullrequestreview-6278849171)）
  `source: review`
- **T2** 逾時測試不在牆鐘上等 deadline 過去。元件透過 `LongSupplier` 讀時間（照 `EmrClusterStorage` 讀 `nanoTime` 的做法），測試直接把時鐘撥過 deadline。（[#10593 review](https://github.com/floci-io/floci/pull/10593#pullrequestreview-6284866643)）
  `source: review`
- **T3** 同樣的測試 helper 只留一份（`assertProcessGone`、`converseAsync`、`systemProfileArn()`、stream 測試的 `write`），inline 寫的同樣程式也要改呼叫 helper。（[#10593 review](https://github.com/floci-io/floci/pull/10593#pullrequestreview-6291360124)、[#10763 review](https://github.com/floci-io/floci/pull/10763#pullrequestreview-6312860112)、[#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866777940)、[#10948 comment](https://github.com/floci-io/floci/pull/10948#discussion_r4902704676)）
  `source: review`
- **T4** 測試 fixture 先把狀態寫好（例如 pid 檔），再送出讓測試往下走的訊號。順序反過來會 race，測試就會 flaky。（[#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866804918)）
  `source: review`
- **T5** 不新增 Quarkus test profile，每個 profile 都會多起一個 Quarkus app。設定併進 `ScopedServiceSettingsProfile`，而且加進去的設定不能讓其他測試在 Windows 上啟動失敗。（[#10593 review](https://github.com/floci-io/floci/pull/10593#pullrequestreview-6273295610)、[#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4867322487)）
  `paths: src/test/**` `source: review`
- **T6** CloudFormation 整合測試用 `CfnStackWaits.createStack/updateStack/deleteStack/output` 和 `CfnRequests.cfn`，不自己寫等待和清理。（[#9940 review](https://github.com/floci-io/floci/pull/9940#pullrequestreview-6143771276)、[#7718 review](https://github.com/floci-io/floci/pull/7718#pullrequestreview-5822387954)、[#8620 review](https://github.com/floci-io/floci/pull/8620#pullrequestreview-5927712043)）
  `paths: src/test/**` `source: review`
- **T7** Floci 在 `CreateChangeSet` 裡就把 change set 做完，測試不用輪詢，改用 `CfnStackTestSupport.createUpdateChangeSet` 和 `replacement`。（[#9940 review](https://github.com/floci-io/floci/pull/9940#pullrequestreview-6144053301)）
  `paths: src/test/**` `source: review`
- **T8** 每一種拒絕和 rollback 順序都要有測試。例如前一次更新已經 commit、下一次被拒時，rollback 不能退回更早的狀態。（[#7718 review](https://github.com/floci-io/floci/pull/7718#pullrequestreview-5976784003)）
  `source: review`
- **T9** 每個接受的 bot bug 修正都附一個回歸測試，回覆時寫出測試名稱。（[#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866777951)、[#10948 comment](https://github.com/floci-io/floci/pull/10948#discussion_r4902704679)）
  `source: review`
- **T10** 改動牽涉好幾個 operation 時，新測試要同時鎖住改了的和沒改的：InvokeModelWithResponseStream 改送 `modelTimeoutException`，ConverseStream 仍是 `modelStreamErrorException`。（[#10948 review](https://github.com/floci-io/floci/pull/10948#pullrequestreview-6320046671)）
  `source: review`
- **T11** 要驗證操作前後狀態沒變，先在操作前把值存起來。記憶體 storage 的 `get` 回傳的就是存著的那個物件，拿 `created` 跟操作後讀回的物件比，等於自己跟自己比。（[#11403 comment](https://github.com/floci-io/floci/pull/11403#discussion_r4964311928)）
  `source: review`
- **T12** mock 只在背景 thread 啟動前 stub 一次。之後要換回傳值，就讓 answer 去讀 `AtomicReference` 之類的東西，不要在別的 thread 還在用同一個 mock 時再 `when(...)`：Mockito 的 `addAnswer` 可能把 answer 掛到別的 thread 的呼叫上，而且不會丟例外。修這類 flake 時，被同一個 race 弄成「因為錯的原因通過」的相鄰測試也一起修。（[#11478](https://github.com/floci-io/floci/pull/11478)）
- **T13** 測試字串不要寫成 `localhost:` 或 `127.0.0.1:` 後面接 port。`ParallelLocksInventoryTest` 只看原始碼文字，會把這種字串當成測試要開連線，要求 class 加 `@ResourceLock(ParallelLocks.PORTS)`，不加 CI 就失敗（#11782 的 `http://localhost:8080: up`）。URL 只是當文字用時，換成 `example.com` 之類的 host；真的會連線才加 lock。（[#11782](https://github.com/floci-io/floci/pull/11782)）
  `paths: src/test/**`

## 程式風格

maintainer 和 bot 談風格時會引用 Floci 的 `AGENTS.md`。

- **C1** 用 pattern-matching `instanceof`（`instanceof ObjectNode node`），不要先 `isObject()` 再轉型。（[#10593 review](https://github.com/floci-io/floci/pull/10593#pullrequestreview-6273295610)、[#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866814263)）
  `source: review`
- **C2** 刻意吞掉的例外，變數取名 `ignored`，旁邊註解寫為什麼安全。`catch (IOException e) { return false; }` 不行。（[#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4881940577)）
  `source: review`
- **C3** 同一段邏輯只放一個地方：OS／路徑判斷、Base64 檢查、`tool_calls` 組裝、錯誤訊息文字、`messages`／`tools` 驗證。優先搬進既有 class 共用，例如 proxy 的 `BedrockOpenAiTranslator`。（[#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866777932)、[#10763 review](https://github.com/floci-io/floci/pull/10763#pullrequestreview-6301845764)、[#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4888289362)、[#10948 comment](https://github.com/floci-io/floci/pull/10948#discussion_r4902704660)、[#8772 review](https://github.com/floci-io/floci/pull/8772#pullrequestreview-5946081120)）
  `source: review`
- **C4** 解析 JSON request body 要開 `FAIL_ON_TRAILING_TOKENS`，照 `AwsJsonController` 的做法。物件後面接垃圾要回 400。（[#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4888312531)、[#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4888289380)）
  `source: review`
- **C5** 文件和任何內容都不能有 em dash，改用冒號、逗號或句號。（[#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4889423319)）
  `source: review`
- **C6** 刪掉某個 matcher 或 helper 的最後一個使用處時，import 也一起刪。checkstyle 不抓沒用到的 import，要自己用 `grep` 確認。（[#11390](https://github.com/floci-io/floci/pull/11390)）

## 行為正確性與 AWS 相容

- **A1** 照 AWS 文件的限制驗證輸入，而且在任何副作用（啟動 command、建立資源）之前就回 400：固定值欄位、數值範圍、Base64、非字串參數、空內容、有 `tool_choice` 卻沒有 tools。（[#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4888312375)、[#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4888312482)、[#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4888269852)、[#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4897009213)）
  `source: review`
- **A2** 轉換時不能默默丟掉呼叫端給的欄位（例如 `messageStop.additionalModelResponseFields`），也不能把非字串值默默變成空值。（[#10593 review](https://github.com/floci-io/floci/pull/10593#pullrequestreview-6273295610)、[#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866788461)、[#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4888269863)）
  `source: review`
- **A3** 每個 operation 用自己 model 裡的例外成員，不沿用別的 operation 的。Javadoc 和文件一起改。（[#10948 review](https://github.com/floci-io/floci/pull/10948#pullrequestreview-6319602746)）
  `source: review`
- **A4** 行為由權威資料決定（model ID、control plane 存的資料），不從 request 內容猜。`anthropic_version` 的 fallback 因此拿掉，profile ARN 要經 control plane 解析。（[#10763 review](https://github.com/floci-io/floci/pull/10763#pullrequestreview-6301845764)）
  `source: review`
- **A5** 取消和 deadline 檢查每條路徑都要跑，包括一開始就拿到 slot 的情況。（[#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866804858)、[#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866788450)）
  `source: review`
- **A6** Floci 的設計前提（developer 自己的 command 可信、在本機使用）可以拿來婉拒 bot 的資源耗盡或資訊外洩建議，但要在 thread 裡寫清楚理由。（[#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866777995)、[#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866778059)）
  `source: review`
- **A7** 其他 backend 也還沒做的跨服務功能（例如套用 guardrail）不用在單一 PR 補，回覆說明這是另一個跨服務的改動即可。（[#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4888289368)）
  `source: review`
- **A8** bot 說的錯誤路徑先實測再決定要不要修。Qodo 說巢狀 regex 會 `StackOverflowError` 變成 500，實測 Java 25 的 `Pattern.compile` 會轉成 `PatternSyntaxException`，回覆附上實測結果就好。（[#11403 comment](https://github.com/floci-io/floci/pull/11403#discussion_r4964331531)）
  `source: review`
- **A9** 「至少要有一個 X」這種存在檢查，要跟實際存進去的邏輯一致。只存 JSON 物件，就只把物件算成存在，不然型別錯的值會通過檢查，卻被存成空的。（[#11403 comment](https://github.com/floci-io/floci/pull/11403#discussion_r4964331488)）
  `source: review`

## CloudFormation provisioner

- **CF1** 舊版 Floci 用 stub 建的資源，下一次 update 時用 `CfnResourceDispatcher.isStub` 判斷，改走 create。（[#7718 review](https://github.com/floci-io/floci/pull/7718#pullrequestreview-5822387954)）
  `source: review`
- **CF2** 必填成員、型別和 key 的檢查不手寫重述 schema。把型別加進 `regen_cfn_property_types.py`，走 `CfnPropertyTypes.HandlerReader`；conditional create-only 用 `regen_cfn_create_only.py` vendor 進來。（[#8620 review](https://github.com/floci-io/floci/pull/8620#pullrequestreview-5925458255)、[#7718 review](https://github.com/floci-io/floci/pull/7718#pullrequestreview-5822387954)）
  `source: review`
- **CF3** 要不要 replacement 用 `ctx.changes(...)` 判斷，跟 change set preview 用同一份資料，不比對自己存的副本。（[#9940 review](https://github.com/floci-io/floci/pull/9940#pullrequestreview-6143771276)）
  `source: review`
- **CF4** 屬於服務本身的驗證（例如數值範圍）放在 `<Svc>Service`，直接呼叫 API 也會套用。缺成員用 `CfnPropertyTypes.modelValidation` 回報。（[#9940 review](https://github.com/floci-io/floci/pull/9940#pullrequestreview-6143771276)）
  `source: review`
- **CF5** tag snapshot 和 rollback 的記錄用 `CfnRollback.putTagSnapshot`／`updateSnapshot`／`snapshotTags`，不手寫。三份以上一樣的 cleanup 邏輯要抽成共用 helper。（[#8772 review](https://github.com/floci-io/floci/pull/8772#pullrequestreview-5946081120)、[#8620 review](https://github.com/floci-io/floci/pull/8620#pullrequestreview-5925458255)）
  `source: review`
- **CF6** 清掉前一次 update 留下的 snapshot，要放在 provision 方法最前面。不然被拒的 update 會連前一次已經 commit 的 update 一起 rollback。（[#7718 review](https://github.com/floci-io/floci/pull/7718#pullrequestreview-5976784003)）
  `source: review`
- **CF7** vendored 的 `cfn-property-types.json` 有衝突時，rebase 後用 make target 重新產生，不手動 merge。（[#7718 review](https://github.com/floci-io/floci/pull/7718#pullrequestreview-5976784003)）
  `source: review`
- **CF8** `replay` rollback 只用在 update 真的沿用同一個 physical id、而且先前的屬性沒有 dynamic reference 的情況，並用測試證明 rollback 後的狀態。（[#10429 review](https://github.com/floci-io/floci/pull/10429#pullrequestreview-6229158377)）
  `source: review`
- **CF9** 被取代的資源由誰記錄，改由 `replacement-policy.tsv` 每個 type 一列決定，大多是 `engine`（dispatcher 自己記）。provisioner 不再呼叫 `ReplacementCleanup.record(...)`，`CfnSchemaCoverageTest` 鎖住 `provisioner` 的數量，只能變少。舊 branch 要跟上。（[#11289](https://github.com/floci-io/floci/pull/11289)、[#11367](https://github.com/floci-io/floci/pull/11367)）

## 文件與 PR 描述

- **D1** maintainer 直接核准的 PR 描述結構：Summary（`Follows #N` 或範圍出處）加上行為條列、Checked end to end（實際用的工具和版本）、編號的 Questions for review、AWS Compatibility（引用 AWS 文件，列出每個測試類別涵蓋什麼）、Checklist 附全綠的 CI run 連結。（[#10948](https://github.com/floci-io/floci/pull/10948)、[#10764](https://github.com/floci-io/floci/pull/10764)）
  `source: review`
- **D2** 有疑問的設計選擇放進 Questions for review。bot 提到同一點時，回覆「這是第 N 題，留給 maintainer」，maintainer 會在 review 裡逐題回答。（[#10948 comment](https://github.com/floci-io/floci/pull/10948#discussion_r4902704687)、[#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4888289396)）
  `source: review`
- **D3** 範圍外的事另開 PR，maintainer 核准時會標「(follow-up, separate PR)」。bot 說需求沒做完時，回覆這是刻意分段。（[#10593 review](https://github.com/floci-io/floci/pull/10593#pullrequestreview-6292442772)、[#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866777925)、[#10763 comment](https://github.com/floci-io/floci/pull/10763#discussion_r4888289349)）
  `source: review`
- **D4** 文件要寫清楚限制和前提：CORS 要加 expose headers、新舊 SDK 的 retry 行為差異、container 要 bind loopback、Testcontainers 的預設 backend。（[#10764 comment](https://github.com/floci-io/floci/pull/10764#discussion_r4888259583)、[#10764 comment](https://github.com/floci-io/floci/pull/10764#discussion_r4888259601)、[#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866778075)、[#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866778080)）
  `source: review`
- **D5** 行為改了，Javadoc、文件、錯誤表格都要同步改成跟程式一致。（[#10948 review](https://github.com/floci-io/floci/pull/10948#pullrequestreview-6319602746)）
  `source: review`
- **D6** 文件裡的範例要實際跑過。botocore 的 `max_attempts` 是重試次數，範例要用 `total_max_attempts`。（[#11021 comment](https://github.com/floci-io/floci/pull/11021#discussion_r4907202304)）
  `source: review`
- **D7** PR 描述不能有 AI 工具署名或相關的 HTML comment。（[#7718 review](https://github.com/floci-io/floci/pull/7718#pullrequestreview-5976784003)）
  `source: review`
- **D8** 有對應的 issue 就用 `Closes #N` 連起來。新功能最好先在 issue 對齊範圍：#10593 依 #9975，#7718 依 #7717。（[#10593 comment](https://github.com/floci-io/floci/pull/10593#issuecomment-7552370340)、[#7718 review](https://github.com/floci-io/floci/pull/7718#pullrequestreview-5822387954)）
  `source: review`
- **D9** Floci 文件保持通用。cli backend 是任何 command 都能實作的 protocol，所以文件不寫特定 adapter 的版本，也不推薦某個工具，那些放在 adapter 自己的 README。（[#11280](https://github.com/floci-io/floci/pull/11280)）
- **D10** 第一次貢獻，或沒人要求的功能，先開 issue 說明範圍，PR 再用 `Closes #N`。（[#11280](https://github.com/floci-io/floci/pull/11280)）

## 流程與回覆

- **P1** 每個 bot thread 都要回：修了就寫 commit sha 和新測試名稱，不修就寫理由（bot 會標成 dismissed）。（[#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866777932)、[#10593 comment](https://github.com/floci-io/floci/pull/10593#discussion_r4866777988)）
  `source: review`
- **P2** 每輪 maintainer review 之後，用一則 comment 逐點對應 commit，附上 CI run 連結。maintainer 下一輪會直接照著核對。（[#10593 comment](https://github.com/floci-io/floci/pull/10593#issuecomment-7574955900)、[#10593 comment](https://github.com/floci-io/floci/pull/10593#issuecomment-7607652271)）
  `source: review`
- **P3** main 前進造成衝突時，maintainer 會要求 rebase，再 force-push 簽章過的 commit。（[#7718 review](https://github.com/floci-io/floci/pull/7718#pullrequestreview-5976784003)）
  `source: review`
- **P4** 同時最多 2 個 open 的非 draft PR，總共最多 4 個（PR template 的 checklist）。（[#10764](https://github.com/floci-io/floci/pull/10764)）
  `source: doc`
- **P5** review 期間的修正可以是獨立的 `fix(...)`／`test(...)` commit。upstream 用 squash merge，以 PR 標題為準，所以標題要涵蓋整個範圍。（[#10948](https://github.com/floci-io/floci/pull/10948)、[#10763](https://github.com/floci-io/floci/pull/10763)）
- **P6** 測試或抽共用的後續清理，maintainer 會建議另開 PR，不擋這次 merge。（[#8772 review](https://github.com/floci-io/floci/pull/8772#pullrequestreview-5949169694)、[#8620 review](https://github.com/floci-io/floci/pull/8620#pullrequestreview-5927712043)）
  `source: review`
- **P7** maintainer 核准時要求的 follow-up 另開 PR，標題用同一個 scope，內文第一句寫「Follow-up to #N, as suggested in its review」。（[#11342](https://github.com/floci-io/floci/pull/11342)、[#11156](https://github.com/floci-io/floci/pull/11156)、[#11148](https://github.com/floci-io/floci/pull/11148)）
- **P8** 回覆 maintainer 的 review 時，留言開頭先 tag 對方。事後編輯補 tag 不一定會通知，要另貼一則。回覆維持 2 到 3 句：commit sha、改了什麼、證據。（[#11710](https://github.com/floci-io/floci/pull/11710)）

## 資料來源：誰決定行為

maintainer 因為這幾條關掉了三個 PR（#11194、#11214、#11245）。

- **S1** IAM 的表格只接受產生出來的資料：botocore、Service Reference、fetcher vendor 進來的 AWS 頁面，以及 `MEASURED`（只限 Service Reference 沒列的 type）。任何手寫的表（例如 `UNCHECKED_OMISSIONS`）都不行，光有量測結果也不夠。（[#11194](https://github.com/floci-io/floci/pull/11194)、[#11214](https://github.com/floci-io/floci/pull/11214)）
  `severity: High` `source: review`
- **S2** 產生器裡「讀了 botocore 的 pattern，卻一次改掉所有 namespace 某一列」的規則（`with_id_or_arn_through`）也算手寫。（[#11214](https://github.com/floci-io/floci/pull/11214)）
  `severity: High` `source: review`
- **S3** service 不能自己決定 request 作用在哪個資源上。`StoredResourceArns` 只回答表格問的問題，不自己判斷 id 是什麼 type；`BedrockService` 裡的分支也不能決定 Converse 作用的 ARN。（[#11214](https://github.com/floci-io/floci/pull/11214)、[#11245](https://github.com/floci-io/floci/pull/11245)）
  `severity: High` `source: review`
- **S4** main 上已經有的寫法不代表能照抄。maintainer 明講 destination-Region expansion 是同一種反模式，不要延伸。（[#11245](https://github.com/floci-io/floci/pull/11245)）
  `severity: High` `source: review`
- **S5** AWS 文件寫的行為要走 vendored 頁面，照 `fetch_bedrock_runtime_required_actions.py` 的做法（#10547），不寫成程式裡的分支。（[#11245](https://github.com/floci-io/floci/pull/11245)）
  `severity: High` `source: review`
- **S6** IAM 相關的 PR 要寫出依據的是哪個 vendored 來源，或哪個可以用 `MEASURED` 的 type。找不到就先在 issue 問，不要先寫 code。（[#11194](https://github.com/floci-io/floci/pull/11194)、[#11214](https://github.com/floci-io/floci/pull/11214)、[#11245](https://github.com/floci-io/floci/pull/11245)）
  `source: review`
- **S7** 一般 API 驗證（非 IAM）可以把量測到的跨欄位規則寫在 service code，用測試固定。model 的限制（長度、pattern、enum、數量）要從 botocore 產生，錯誤訊息一律透過 `core.common.SmithyValidationErrors`（`lengthOutOfRange`、`pattern`、`validationException`）產生，不自己組 Smithy 的訊息字串。（[#11278](https://github.com/floci-io/floci/pull/11278)）
- **S8** 同一個 package 裡重複的 400 `ValidationException` 小工具（`invalid(String)`、`InvokeModelBodies.invalid`、`BedrockTokenCounter` 內建的那個）收成一個 package 層級的 helper。（[#11278](https://github.com/floci-io/floci/pull/11278)）
- **S9** 已經有共用的轉換工具就用它。布林值讀 `JsonBooleanCoercion.named`（SES v2、KMS 已經在用），存的是 Bedrock 會存的值，request 保留原樣。（[#11148](https://github.com/floci-io/floci/pull/11148)、[#11155](https://github.com/floci-io/floci/pull/11155)）
- **S10** 檢查的先後順序照量測結果排，並在 PR 寫出量到的順序。（[#11148](https://github.com/floci-io/floci/pull/11148)、[#11155](https://github.com/floci-io/floci/pull/11155)）
- **S11** 同一條規則（例如 profile 的 scope）只寫在一個 helper，control plane、IAM 展開和 runtime 都走它，才不會彼此不一致。（[#11156](https://github.com/floci-io/floci/pull/11156)）
- **S12** 會回 400 的查詢和驗證要放在串流開始之前，確保錯誤比任何 bytes 先送出。（[#11156](https://github.com/floci-io/floci/pull/11156)）
- **S13** 新欄位只在適用時出現（例如只有 application profile ARN 才帶 `profileModelIds`），現有的 command 完全不受影響。（[#11149](https://github.com/floci-io/floci/pull/11149)）
- **S14** 同一個功能在不同 backend 盡量一致。cli 加了 header，stub 也要從它的假資料帶同樣的 header。（[#11342](https://github.com/floci-io/floci/pull/11342)）
- **S15** 同一個 service 的錯誤格式不一定處處一致：Bedrock 有的 list 超過上限會寫出整個 list，有的不會。所以寫不寫值要依每個 shape 或 list 個別決定，不要整個 check 一起決定。判斷前先查 AWS 的 evaluation suite（https://github.com/aws/aws-emulator-evaluation-suite ，`behavioral/<service>/` 底下有 AWS 實際回應的紀錄），當作量測以外的證據。（[#11462](https://github.com/floci-io/floci/pull/11462)）
- **S16** 共用 helper 加新選項時，預設值要讓既有使用者完全不變（`StructureText.quotes` 預設 true，EventBridge V2 不受影響），並用簡單的 lambda 測試鎖住這個預設。選項以 list 自己的 shape 名稱為 key，不用 element 的，兩個結構一樣的 list 才能分開決定。（[#11473](https://github.com/floci-io/floci/pull/11473)）

## 照 AWS 行為實作

guardrail 系列（#11574、#11710、#11576、#11782、#11791、#11924）的教訓。審查任何「照 AWS 行為」的變更前先讀這一節。

- **G1** 寫任何錯誤路徑或回應欄位之前，先把 evaluation suite 的 `wire/<service>/*.json`（逐字的 request/response 紀錄）和 `behavioral/` 都 grep 一遍，逐條對齊。#11574 多跑了好幾輪，就是因為只看 `behavioral/`，其他用猜的：路徑判斷順序（先 identifier 再 version）、`INVALID_GUARDRAIL_ID` 的訊息、`No action.`、`output`、`blockedResponse`、regex 的免費單位，maintainer 都是拿 `wire/` 的紀錄來指正。（[#11574 review](https://github.com/floci-io/floci/pull/11574#pullrequestreview-6428003120)、[#11574 review](https://github.com/floci-io/floci/pull/11574#pullrequestreview-6430259212)）
  `source: review`
- **G2** model 的限制（union、pattern、長度、enum）不手寫重述，也不寫沒有出處的錯誤訊息，例如自創的 "Member must have exactly one member set"。產生器缺功能就在產生器加 opt-in（`request_shapes.py` 的 `union=True`），訊息用 API Reference 的原文。（[#11574 comment](https://github.com/floci-io/floci/pull/11574#issuecomment-7868989650)）
  `source: review`
- **G3** 先找有沒有共用元件再寫：`core.common.DeadlineCharSequence`（regex 回溯保護）、`RequestConstraintCheck.StandardMessages`（只改一個方法就繼承它，不要整份轉發）、`core.common` 的 event stream encoder/decoder。另寫一份同功能的 class，maintainer 一定會要求併回去。（[#11574 review](https://github.com/floci-io/floci/pull/11574#pullrequestreview-6423382894)、[#11574 review](https://github.com/floci-io/floci/pull/11574#pullrequestreview-6426520765)）
  `source: review`
- **G4** 測試 fixture 也只留一份。新測試要建 guardrail、寫 policy 時，先找既有的 builder（`BedrockEnforcedGuardrailFixtures`），把重複的搬進共用 fixture，原本那幾個測試也改用它，maintainer 沒點名的其他份也一起收進來。（[#11710 review](https://github.com/floci-io/floci/pull/11710#pullrequestreview-6434711916)、[#11710 review](https://github.com/floci-io/floci/pull/11710#pullrequestreview-6439150703)）
  `source: review`
- **G5** 只實作有紀錄的行為。沒紀錄的情況（例如 INPUT 缺 grounding source 或 query）不要猜一個拒絕。文件要把「AWS 有錄到的」和「Floci 自己的選擇」分開寫，沒錄到的不能寫得像事實。（[#11574 review](https://github.com/floci-io/floci/pull/11574#pullrequestreview-6430259212)、[#11710](https://github.com/floci-io/floci/pull/11710)）
  `source: review`
- **G6** 行為改變會影響現有使用者時（例如原本被忽略的 `guardrailConfig` 開始套用），tracker 或 issue 承諾過的開關要照做。#11576 原本拿掉 `guardrails.enabled`，Qodo 指出這跟 #11264 寫的「behind a flag that is off by default」不一致，最後恢復成預設關閉。要改這種承諾先問 maintainer，不要在 PR 裡自己改掉，開關關閉的路徑也要有測試。（[#11576](https://github.com/floci-io/floci/pull/11576)）
  `source: review`
- **G7** 遮罩（ANONYMIZE）不是封鎖。兩者 ApplyGuardrail 都回 `GUARDRAIL_INTERVENED`，要用 `blockedResponse` 區分。輸入被遮罩時，模型要讀遮罩後的文字繼續回答，不能把遮罩後的問題當成答案。（[#11576](https://github.com/floci-io/floci/pull/11576)）
- **G8** 資源存不存在、請求形狀對不對，要在呼叫 backend 前檢查完，跟輸入有沒有文字無關，只有圖片也要先拒絕。串流的 HTTP 200 一旦送出，之後的錯誤要轉成 event stream 的 exception frame，不能讓 client 收到斷掉的串流。（[#11576](https://github.com/floci-io/floci/pull/11576)）
- **G9** 串流在檢查完成前失敗時，只送 exception，不能把還沒檢查的內容送給 client。測試要涵蓋「受限文字 delta 之後接 exception」，不能只測 `messageStart` 接 exception。（[#11576](https://github.com/floci-io/floci/pull/11576)）
- **G10** 新功能碰到前一個 PR 加的拒絕規則時要一起考慮。#11710 讓 OUTPUT 缺 grounding source 會被拒，Converse 的輸出檢查就要帶上輸入的 `grounding_source`／`query`，沒有就在呼叫模型前拒絕，不能等模型跑完才回 400。（[#11576](https://github.com/floci-io/floci/pull/11576)）
- **G11** 修 bug 不能讓原本正常的輸入變差。#11782 為了擋 URL 帳密外露，先改成 host 後面只能接清單內的字元，結果 URL 後面接反引號、全形句號、不換行空格、破折號或 Markdown 連結時整段不再遮罩。reviewer 列成 nit、文件也寫了，maintainer 仍要求改回只拒絕 `@` 或非 port 的 `:`。行為退步就算有文件說明也要修，並用測試鎖住原本正常的輸入。（[#11782](https://github.com/floci-io/floci/pull/11782)）
  `source: review`
- **G12** AWS 文件的前提條件清單本身就是依據。`bedrock:GetGuardrail`、`bedrock:RenderPrompt` 只出現在 inference prerequisites，Service Reference 沒列，maintainer 仍要求兩個都檢查。不要因為 Service Reference 沒列，就把文件寫明的權限留給 maintainer 決定。（[#11791](https://github.com/floci-io/floci/pull/11791)）
  `source: review`
- **G13** 跨操作的行為（例如 guardrail）放在 service 層、包在 backend 呼叫外面，跟 Converse 一樣，backend 不知道它存在。#11924 第一版在 `BedrockBackend` 加了 guardrail overload、把兩條 InvokeModel 路徑複製進 `CliBackend`，maintainer 要求 `CliBackend` 只開放 body 翻譯，由 service 翻譯、用 `ConverseGuardrail` 包住呼叫、再翻回去。加這類行為前，先看相鄰的操作把它放在哪一層。（[#11924](https://github.com/floci-io/floci/pull/11924)）
  `source: review`
- **G14** guardrail 自己寫的答案：被攔下時拿掉 tool call，stop reason 是 `end_turn`（OpenAI 是 `stop`）；遮罩時保留模型的 stop reason 和 tool call。#11924 的串流被攔下時留著 `tool_use` 卻沒有 tool block，client 的下一步會壞。改寫答案內容時，stop reason 要一起檢查。（[#11924](https://github.com/floci-io/floci/pull/11924)）
- **G15** user guide 跟實際紀錄矛盾，或兩邊都沒紀錄時，變更要以 AWS 實測為準，不能只照其中一邊。#11924 的 user guide 說 body 沒有 `amazon-bedrock-guardrailConfig` 會報錯，實際紀錄卻正常回答，實測 AWS 接受並檢查整段 prompt；tag 被拿掉、suffix 不符的 tag 不檢查、`tagSuffix` 的格式，也都只有量測才知道。變更沒量測就選邊時，審查要求補量測；PR 和文件只寫量到的行為，不放 account 或資源 id。（[#11924](https://github.com/floci-io/floci/pull/11924)）
- **G16** 串流已經為了檢查留住整段答案時，後面不要再複製一整份：收到完整 frame 就轉送（`AwsEventStreamDecoder.messages`），結束時剩下的位元組要當成 truncated stream 報錯，不能丟掉。（[#11924](https://github.com/floci-io/floci/pull/11924)）
