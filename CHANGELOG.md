# Changelog

## [0.12.2](https://github.com/technicalpickles/cq/compare/v0.12.1...v0.12.2) (2027-01-01)


### Bug Fixes

* accept a UUID prefix for --session ([#103](https://github.com/technicalpickles/cq/issues/103)) ([1efb7e5](https://github.com/technicalpickles/cq/commit/1efb7e5498d6f2949d8b0ed61e4d678e9f7e1f8d))

## [0.12.1](https://github.com/technicalpickles/cq/compare/v0.12.0...v0.12.1) (2026-12-30)


### Bug Fixes

* index huge transcripts within the default memory limit ([#100](https://github.com/technicalpickles/cq/issues/100)) ([01a885e](https://github.com/technicalpickles/cq/commit/01a885e1f1ba9a85b7129267571b2223efb604de))

## [0.12.0](https://github.com/technicalpickles/cq/compare/v0.11.2...v0.12.0) (2026-12-28)


### Features

* **plugin:** point the agent at cq after a compaction ([#99](https://github.com/technicalpickles/cq/issues/99)) ([a461be7](https://github.com/technicalpickles/cq/commit/a461be7ee0f23c08ea059b8bea00853cf3a4322c))


### Bug Fixes

* **deps:** clear the open Dependabot alerts ([#97](https://github.com/technicalpickles/cq/issues/97)) ([241eb0a](https://github.com/technicalpickles/cq/commit/241eb0a0523074cfee5b06e72c5cd0ec70abb8ee))

## [0.11.2](https://github.com/technicalpickles/cq/compare/v0.11.1...v0.11.2) (2026-11-13)


### Bug Fixes

* **deps:** update rust crate zip to v9 [security] ([#88](https://github.com/technicalpickles/cq/issues/88)) ([468b1ff](https://github.com/technicalpickles/cq/commit/468b1ffea4611526cc4a19551539c73263aa8697))

## [0.11.1](https://github.com/technicalpickles/cq/compare/v0.11.0...v0.11.1) (2026-11-08)


### Bug Fixes

* index each file in one transaction ([#86](https://github.com/technicalpickles/cq/issues/86)) ([9f59436](https://github.com/technicalpickles/cq/commit/9f59436533ff4fc440fc3fe38d8350fd2e0b6944))


### Performance Improvements

* materialize tool_calls, tool_results and hook_events at index time ([#85](https://github.com/technicalpickles/cq/issues/85)) ([938bd7b](https://github.com/technicalpickles/cq/commit/938bd7b5cc64f15ee7ded526244d69151a075699))

## [0.11.0](https://github.com/technicalpickles/cq/compare/v0.10.2...v0.11.0) (2026-10-20)


### Features

* give dev builds their own cache by default ([#82](https://github.com/technicalpickles/cq/issues/82)) ([9c69a76](https://github.com/technicalpickles/cq/commit/9c69a76404300aab88d3af0f51d6f5bd1ff4119d))


### Performance Improvements

* compute sessions.first_user_message with arg_min instead of a subquery ([#76](https://github.com/technicalpickles/cq/issues/76)) ([1b16059](https://github.com/technicalpickles/cq/commit/1b16059b299f9953c85d23deeb6e3ca7ec4a6e31))
* materialize messages at index time ([#81](https://github.com/technicalpickles/cq/issues/81)) ([2bddc41](https://github.com/technicalpickles/cq/commit/2bddc41e4fd9afe233767603c7a39f42ff89196d))
* narrow Codex view bodies to Codex files before parsing JSON ([#80](https://github.com/technicalpickles/cq/issues/80)) ([78d3ce0](https://github.com/technicalpickles/cq/commit/78d3ce09d07eeab82e887bce6adb781bc89f949c))

## [0.10.2](https://github.com/technicalpickles/cq/compare/v0.10.1...v0.10.2) (2026-10-16)


### Bug Fixes

* cap DuckDB threads and memory per cq process ([#70](https://github.com/technicalpickles/cq/issues/70)) ([6b60cdc](https://github.com/technicalpickles/cq/commit/6b60cdcb6ac6c716985331162fda718277502397))
* stop messages view from running UNNEST subqueries on every query ([#69](https://github.com/technicalpickles/cq/issues/69)) ([052cd9d](https://github.com/technicalpickles/cq/commit/052cd9dffcb402e7a45302154119baa07558a8b8))

## [0.10.1](https://github.com/technicalpickles/cq/compare/v0.10.0...v0.10.1) (2026-10-15)


### Bug Fixes

* document glibc 2.35 minimum for Linux release binaries ([#67](https://github.com/technicalpickles/cq/issues/67)) ([d5f9323](https://github.com/technicalpickles/cq/commit/d5f932323c868e62aeae236ec71d0f4f584f72d3))

## [0.10.0](https://github.com/technicalpickles/cq/compare/v0.9.1...v0.10.0) (2026-10-08)


### Features

* add prompt provenance columns to messages view ([#62](https://github.com/technicalpickles/cq/issues/62)) ([fc9ab0b](https://github.com/technicalpickles/cq/commit/fc9ab0bae530c3cccfeea88a2ee1ae8380a4697a))


### Performance Improvements

* **cache:** compress the cache by recreating it at DuckDB's latest storage format ([#65](https://github.com/technicalpickles/cq/issues/65)) ([686d5b6](https://github.com/technicalpickles/cq/commit/686d5b64f58be44adfbacc6474a7d927c1a7e9fd))

## [0.9.1](https://github.com/technicalpickles/cq/compare/v0.9.0...v0.9.1) (2026-09-16)


### Bug Fixes

* add required path field to dotslash-config.json ([#60](https://github.com/technicalpickles/cq/issues/60)) ([16b1954](https://github.com/technicalpickles/cq/commit/16b19540df1ca218fceaf2640e5eb61e1a29b7d5))

## [0.9.0](https://github.com/technicalpickles/cq/compare/v0.8.0...v0.9.0) (2026-09-16)


### Features

* **cq:** add cq bundle command ([#55](https://github.com/technicalpickles/cq/issues/55)) ([12df28f](https://github.com/technicalpickles/cq/commit/12df28f641599e405302de354db44c98cabf5955))

## [0.8.0](https://github.com/technicalpickles/cq/compare/v0.7.0...v0.8.0) (2026-09-15)


### Features

* **cq:** add a native Firefox Profiler emitter alongside Perfetto ([#51](https://github.com/technicalpickles/cq/issues/51)) ([3201b55](https://github.com/technicalpickles/cq/commit/3201b556aaa6ccd06937a0a1a8ba45b0eccbccf8))
* **cq:** add cq trace --open ([#52](https://github.com/technicalpickles/cq/issues/52)) ([bc674e9](https://github.com/technicalpickles/cq/commit/bc674e9bf367e85f8a6e34c9e7b67720fd347d1a))

## [0.7.0](https://github.com/technicalpickles/cq/compare/v0.6.0...v0.7.0) (2026-09-11)


### Features

* **indexer:** read spawn metadata from subagent sidecars ([1db6542](https://github.com/technicalpickles/cq/commit/1db6542f88a694437b387f65ce217880482b5e5b))
* **trace:** add span and gap model behind cq trace --json ([29cf19e](https://github.com/technicalpickles/cq/commit/29cf19e50a8ec14b7ef1dc3622ec768285d0363e))
* **trace:** emit Chrome Trace Event JSON for Perfetto ([1c162ee](https://github.com/technicalpickles/cq/commit/1c162ee1c271b5c9117d94d47d8e9379274b7b67))
* **trace:** group lanes under their depth-1 ancestor ([c44a91b](https://github.com/technicalpickles/cq/commit/c44a91b93df4188500bc5e2d3316f4ec832d3f57))
* **trace:** render a terminal waterfall with an explicit scale ([90e6014](https://github.com/technicalpickles/cq/commit/90e60143d6bd44edd605974d4f2d35dcbc6e9ed9))
* **trace:** surface a gap's closing text as args.detail too ([0098e69](https://github.com/technicalpickles/cq/commit/0098e695733adcadf1dac40c46f506ec80279607))
* **views:** add agents view, one row per subagent lane ([742279e](https://github.com/technicalpickles/cq/commit/742279e1eaf5972efb784712051352809ee3a9fe))
* **views:** expose timestamp on tool_results ([8059009](https://github.com/technicalpickles/cq/commit/805900990d8803dbd6bb21037fdd2def66dfffc0))


### Bug Fixes

* **trace:** avoid panic on non-ASCII window bounds, add parse_bound tests ([c748dd8](https://github.com/technicalpickles/cq/commit/c748dd84fa0b0c80e55001d2901697e88cdb2c02))
* **trace:** surface tool-call args to Firefox Profiler via args.detail ([0cea000](https://github.com/technicalpickles/cq/commit/0cea000e36874e6d016ee6401b04046434e85547))

## [0.6.0](https://github.com/technicalpickles/cq/compare/v0.5.0...v0.6.0) (2026-08-28)


### Features

* add BM25 full-text search ([ade3626](https://github.com/technicalpickles/cq/commit/ade36264aee061def0963964c5ad36dd25f55834))
* add BM25 full-text search ([1e93ec7](https://github.com/technicalpickles/cq/commit/1e93ec772e1e5101e32980998ba7fc5c87b033b8))
* **search:** add a staleness window and collapse results per session ([323130d](https://github.com/technicalpickles/cq/commit/323130d53d52cabe3b4977ff38899cd11c3b4d25))


### Bug Fixes

* **search:** address scoped search review feedback ([e6c5395](https://github.com/technicalpickles/cq/commit/e6c53953da32ac710cec0b4e6f3b23d248591f5f))
* **search:** preserve index across rebuild failures ([caa36e0](https://github.com/technicalpickles/cq/commit/caa36e0ca61b072fd7665c4e782bcf61d5613055))

## [0.5.0](https://github.com/technicalpickles/cq/compare/v0.4.0...v0.5.0) (2026-08-26)


### Features

* add Codex session support ([eae5114](https://github.com/technicalpickles/cq/commit/eae5114415bca951a0bdfd88e7c5a5967be0a1fe))
* index Codex sessions ([d58d73b](https://github.com/technicalpickles/cq/commit/d58d73b92cce16198a0b4f7f47863910aa36ca1a))
* scope queries to active Codex harness ([c2bdafe](https://github.com/technicalpickles/cq/commit/c2bdafe6cc7146ff5339ac419f7eb34be1450305))
* scope queries to active Codex harness ([dbab68b](https://github.com/technicalpickles/cq/commit/dbab68bbfe80651df9618744f63f7114506c3517))
* scope queries to active Codex harness ([9262fe3](https://github.com/technicalpickles/cq/commit/9262fe3e5eb53e5c706f6c8154f734e740d9d168))


### Bug Fixes

* avoid scope hints for raw SQL ([6efa584](https://github.com/technicalpickles/cq/commit/6efa584023493bfa9b85dcb52872c0e5fbefd5fc))
* avoid scope hints for raw SQL ([a1c9ad4](https://github.com/technicalpickles/cq/commit/a1c9ad40c15290c8ebb1f88c6bc6951956b613c0))
* default non-Codex queries to Claude ([9da56f9](https://github.com/technicalpickles/cq/commit/9da56f924b2dadb88df49cec083091f06c8d0527))
* default non-Codex queries to Claude ([b177b6c](https://github.com/technicalpickles/cq/commit/b177b6cefd0d48d57fd0478f7a6b5a63aa7811a6))
* derive Codex sessions from CODEX_HOME ([d746254](https://github.com/technicalpickles/cq/commit/d7462544f601472318ac59bbd80fc413aee6b230))
* keep inferred scope in JSON output ([a2ec84b](https://github.com/technicalpickles/cq/commit/a2ec84bb0c004935037f1f045fc941604b7ab4b8))

## [0.4.0](https://github.com/technicalpickles/cq/compare/v0.3.0...v0.4.0) (2026-08-07)


### Features

* multi-value --grep (OR match) and --result-grep for tool output content ([acb51f0](https://github.com/technicalpickles/cq/commit/acb51f070b8020443f68fd3b152895214264a0c2))
* multi-value --grep (OR match) and --result-grep for tool output content ([f737d3b](https://github.com/technicalpickles/cq/commit/f737d3bd3dbd20537778b00b5e56f687a69e312d))

## [0.3.0](https://github.com/technicalpickles/cq/compare/v0.2.1...v0.3.0) (2026-07-31)


### Features

* add hook_events view and cq hooks subcommand ([eaae821](https://github.com/technicalpickles/cq/commit/eaae8216d7f77e2e96fe7e41b389e3f9a46a4fad))


### Bug Fixes

* address code review warnings on hook_events docs and table rendering ([4ae54c8](https://github.com/technicalpickles/cq/commit/4ae54c8ce6cbd562c8368f523da7f7b684eb7d7d))
* curate context-flag output to 4 columns in Default and Table modes ([5f72494](https://github.com/technicalpickles/cq/commit/5f724948fff5ab21235cab155418aacae6cf9253))
* skip records DuckDB's JSON reader rejects instead of crashing ([967dec9](https://github.com/technicalpickles/cq/commit/967dec91bd643c879dd273414079448bedada0d5))
* skip records DuckDB's JSON reader rejects instead of crashing :bug: ([c743865](https://github.com/technicalpickles/cq/commit/c7438656a6ce138d63241b1982298c395334e34d))

## [0.2.1](https://github.com/technicalpickles/cq/compare/v0.2.0...v0.2.1) (2026-07-07)


### Bug Fixes

* recognize advisor() calls in tool_calls/tool_results views ([411ab68](https://github.com/technicalpickles/cq/commit/411ab68bb790a6df8d1c2d352f3e5d30c51f4e25))
* recognize advisor() calls in tool_calls/tool_results views ([81cee42](https://github.com/technicalpickles/cq/commit/81cee42896077ddddb61998b4f630b81253b88c2))

## [0.2.0](https://github.com/technicalpickles/cq/compare/v0.1.0...v0.2.0) (2026-06-30)


### Features

* add --count-by aggregation to tools, messages, and sessions ([2e62b06](https://github.com/technicalpickles/cq/commit/2e62b06dc729ca74381a09064069afea221c6423))
* add --fields flag for extracting input JSON fields as columns ([2aa4f3f](https://github.com/technicalpickles/cq/commit/2aa4f3fec9973842d8afae528c466a6dba6e573e))
* add --fields to messages and sessions commands ([28faaab](https://github.com/technicalpickles/cq/commit/28faaab0c8962d292208d6e8e333368727d66a09))
* add --offset flag for pagination ([4e1bde2](https://github.com/technicalpickles/cq/commit/4e1bde2cf9fee5d2a4a53992fcc3334d838ad25c))
* add --wide flag and TTY-aware truncation ([1cb112c](https://github.com/technicalpickles/cq/commit/1cb112c30d706ffc5a2d48f6c99fcf0c181222ea))
* add bar chart and oneline renderers for tools command ([a61ebb0](https://github.com/technicalpickles/cq/commit/a61ebb0ca332d208494229c8c9f997fc2b95f571))
* add cache module with persistent DB lifecycle ([58b6e55](https://github.com/technicalpickles/cq/commit/58b6e55cc5730b0ed6ee5548edf575679a0a27c6))
* add claude-plugin subdir for marketplace packaging ([3893ff8](https://github.com/technicalpickles/cq/commit/3893ff88254b850117d3656e2619540eead446d5))
* add indexer module with incremental file sync ([9fdf0c8](https://github.com/technicalpickles/cq/commit/9fdf0c898e36efab6e75f0692b021089ac575e95))
* add last_sync_at to cache_meta schema (v2) ([9a8a457](https://github.com/technicalpickles/cq/commit/9a8a457e4aaf2ef22574d1786d8d09f8dab98ba7))
* add oneline and light table renderers for messages ([128ad66](https://github.com/technicalpickles/cq/commit/128ad6661ac66cb6b4129f31bc587ccd2b229a7f))
* add oneline and light table renderers for sessions ([5ed91ea](https://github.com/technicalpickles/cq/commit/5ed91ead5a97d2d74ae31a94778eb1ee806740ff))
* add oneline and light table renderers for sessions ([f707830](https://github.com/technicalpickles/cq/commit/f7078306019da10af68bec865dea454a0da27f12))
* add per-command renderers for tools and messages ([80f79fd](https://github.com/technicalpickles/cq/commit/80f79fd8c466221984dbc903720b559c379bd2d9))
* add projects subcommand for per-project summary ([6d6199a](https://github.com/technicalpickles/cq/commit/6d6199ae64c0984e05dacbebcc0e852825184438))
* add QueryScope with duration parsing and TranscriptProvider trait ([7b86603](https://github.com/technicalpickles/cq/commit/7b866036de9bcb38a8bd7c448cfece90e6e4439c))
* add session timeline view ([63667ff](https://github.com/technicalpickles/cq/commit/63667ff04b5f6fd8a2b46434d0488bfbb5f57881))
* add startup progress feedback on stderr ([e019682](https://github.com/technicalpickles/cq/commit/e019682df02f9fb3929197ae89f7322186da94d7))
* add style module with color, truncation, time, and layout helpers ([6b3518b](https://github.com/technicalpickles/cq/commit/6b3518b006458ac9eecefca93fa9e1f5621335ea))
* add SyncMode enum and --no-reindex flag ([72ca3c0](https://github.com/technicalpickles/cq/commit/72ca3c0aee111d6b50036f960b747d6e0313bac5))
* add SyncScope enum for targeted sync ([c2c223f](https://github.com/technicalpickles/cq/commit/c2c223f87a231847f09fe8b85c14aceac8232f50))
* add table and JSON output formatting ([32a102c](https://github.com/technicalpickles/cq/commit/32a102cbbfcbeae509a9b36b3caa3d242ddca183))
* auto-scope to current project directory ([d557152](https://github.com/technicalpickles/cq/commit/d557152f7a00ba16868b8ccb926c33a72b209aa6))
* capture subagent agentType from meta.json into file_registry ([d865669](https://github.com/technicalpickles/cq/commit/d8656697678861fe70731c43eaa0209d98194fd6))
* **cli:** add -A/-B/-C flags to tools and messages commands ([660009e](https://github.com/technicalpickles/cq/commit/660009e26fe6185b9044cdf6aeccbb4afdc0c5ff))
* **cli:** add ContextWindow and count-by conflict check ([ca19125](https://github.com/technicalpickles/cq/commit/ca19125a7252debbf9e767bfaf92c1cad01cab27))
* **cli:** support --version ([f57ae33](https://github.com/technicalpickles/cq/commit/f57ae3387dbc981fe7fe930d296be1981332b5c1))
* **context:** add ContextSqlBuilder for message-level windows ([3cc19e7](https://github.com/technicalpickles/cq/commit/3cc19e72c434d2f1e459705b7b8597fd9faffad8))
* **cq:** --source flag, active-source auto-scope and hint ([fabd229](https://github.com/technicalpickles/cq/commit/fabd229fdef88c9ecdc9589c837e597c29ce04ad))
* **cq:** --source scope filter across commands ([fab5237](https://github.com/technicalpickles/cq/commit/fab5237b513e9dda3035d7297b360e7a9583292f))
* **cq:** add Source type and cenv source discovery ([880cf92](https://github.com/technicalpickles/cq/commit/880cf92e275961b0e7b6ae80117d0e10a66c6cbe))
* **cq:** cache schema v4 adds source column to file_registry ([1d6fc2b](https://github.com/technicalpickles/cq/commit/1d6fc2b7506678758cc1e975c5484296e2a2bb4f))
* **cq:** ClaudeProvider holds a source list, unions discovery ([bc778fb](https://github.com/technicalpickles/cq/commit/bc778fbb4b7df389d1e87443609e40fb9b37df4e))
* **cq:** derive source column in views; QueryScope.source ([07bf203](https://github.com/technicalpickles/cq/commit/07bf203ea032c3e55342298a6bbb34aaf506fa2e))
* **cq:** implementation plan for UX improvements ([ee0de43](https://github.com/technicalpickles/cq/commit/ee0de43c29cf75ec1c9b31dc87ad582c347c3ad9))
* **cq:** index source per file; multi-source sync orchestrator ([0fd5f22](https://github.com/technicalpickles/cq/commit/0fd5f22d7f4350d459adad73bac9d58f04649c08))
* **cq:** show source column in multi-source sessions output ([910ef52](https://github.com/technicalpickles/cq/commit/910ef52c70e73e1a8b7ea3ab9af9b06fc57d47e8))
* decode project paths for human-readable output ([d4328b2](https://github.com/technicalpickles/cq/commit/d4328b2daee0466055d299a390f2349e1f2e7974))
* derive SyncScope from --project flag ([61d351f](https://github.com/technicalpickles/cq/commit/61d351f134bfce0134da227d65f7597cd473e9bf))
* implement Claude Code provider with file discovery and path encoding ([7d654ab](https://github.com/technicalpickles/cq/commit/7d654ab7af42d23e5cdcb2e00d00b2b085bf193c))
* implement DuckDB view registration for transcript querying ([0ed9fe9](https://github.com/technicalpickles/cq/commit/0ed9fe9c30f68ca05220666d8f076a7f0ccef463))
* implement mtime fast path and file locking in indexer ([eaf4ecf](https://github.com/technicalpickles/cq/commit/eaf4ecf937e3018c60d809f3aaad55145448d49a))
* implement sessions, tools, messages, sql, and schema commands ([275835b](https://github.com/technicalpickles/cq/commit/275835b62646ce0b2ea8d0710294bac99a9f996b))
* initialize cq project with ([4b8270d](https://github.com/technicalpickles/cq/commit/4b8270db3f56ddea345f8a60ada6604617a49448))
* keep sessions counts main-loop-only, add subagent_count ([fe28c5a](https://github.com/technicalpickles/cq/commit/fe28c5af3be339eec8dad97580bd37ea4544a912))
* **messages:** support -A/-B/-C context flags ([689d3e5](https://github.com/technicalpickles/cq/commit/689d3e5920488a28b2079c3c94fce9721c24d9fb))
* migrate view SQL from struct dot notation to json_extract ([c58517a](https://github.com/technicalpickles/cq/commit/c58517ad7a331b50924de7b92e27d07185604d5e))
* one row per session in sessions view, project from main-loop ([5f6f624](https://github.com/technicalpickles/cq/commit/5f6f6246abcf089c33ea727d4cce1de40af5320e))
* **output:** dim context rows and separate groups with -- in TTY mode ([4e4b519](https://github.com/technicalpickles/cq/commit/4e4b519c780b3d0f7e665bf21b436aed08215248))
* recurse in discover_files, match session by parent dir ([945cc44](https://github.com/technicalpickles/cq/commit/945cc4432520fc660cc5af81cf3c160c2effc983))
* recurse into subagents/ when scanning, exclude journal.jsonl ([4407e66](https://github.com/technicalpickles/cq/commit/4407e667fab69efc0d56c44206269af0572297dc))
* recursive max_dir_mtime so Auto-sync detects deep subagent files ([9bd2f94](https://github.com/technicalpickles/cq/commit/9bd2f9413240a7eff801c04c722c96ee17a03be4))
* show contextual suggestions on empty results ([d46ebf6](https://github.com/technicalpickles/cq/commit/d46ebf6566563f1645ee8e7c800204bd477a5201))
* show project path in auto-scope hint instead of leaf name ([507af96](https://github.com/technicalpickles/cq/commit/507af96c47a50c37d7d6ace02c7848c326232bd3))
* show truncation hints when --limit caps results ([bcc1303](https://github.com/technicalpickles/cq/commit/bcc1303524ade147c4ae810e15ed8d6164c7511a))
* **sql:** hint on timestamp date-math errors ([7a5aad6](https://github.com/technicalpickles/cq/commit/7a5aad691cb088b351a3453fdd73ab83e4aa446f))
* support --limit 0 for unlimited results ([428c07c](https://github.com/technicalpickles/cq/commit/428c07cc639153603181dedec9125b5815ca4080))
* tag row-level views with agent_id and is_sidechain ([1594b36](https://github.com/technicalpickles/cq/commit/1594b36f50d7940442c842b6449b67c455ed9acc))
* **tools:** support -A/-B/-C context flags ([beeffb0](https://github.com/technicalpickles/cq/commit/beeffb04640638ddff9a1308250e7293baa26d42))
* **ux:** align help text and error messages to consistent template ([d1f12a3](https://github.com/technicalpickles/cq/commit/d1f12a39781e19a28ae72b776945c439e0833b1e))
* validate --session as UUID with clear error messages ([3ba04f3](https://github.com/technicalpickles/cq/commit/3ba04f300ab75d65f83137df3fb2759efef954e8))
* wire cache into boot path with --reindex flag ([78005ca](https://github.com/technicalpickles/cq/commit/78005ca2cbeb155793f0a043570b61298d076016))
* wire CLI entry point with clap argument parsing ([18a9c20](https://github.com/technicalpickles/cq/commit/18a9c20ea8fd58ff7b24fe39ad43851ae57793d4))
* wire CLI entry point with clap argument parsing ([b35b080](https://github.com/technicalpickles/cq/commit/b35b08011a3f3fcd15ab79fe92ff303affa10479))
* wire SyncMode and SyncScope through to indexer ([7ea06ea](https://github.com/technicalpickles/cq/commit/7ea06ea25680d797576285091f4f259d2606b0bb))


### Bug Fixes

* add "No results." guard to print_light_table ([b198a6a](https://github.com/technicalpickles/cq/commit/b198a6a1d09fe2e62a734184bea29ad1a0c2c67b))
* align len&lt;2 path in since_timestamp to error template ([c498f0f](https://github.com/technicalpickles/cq/commit/c498f0f89cd5624522fe593b006b5bbe326d5ea0))
* **context:** empty-result, --fields conflict, README, clippy ([802e9dc](https://github.com/technicalpickles/cq/commit/802e9dc5dfe8652842f420551188d910717761c1))
* **cq:** add missing View enum and provider trait methods ([e125b52](https://github.com/technicalpickles/cq/commit/e125b52a5ffa28fad17a2381f32522d4dec1c145))
* **cq:** filter tools summary mode by source ([e4d5d2a](https://github.com/technicalpickles/cq/commit/e4d5d2a1170cac3627fcd8b3ffb799b5709c4e9a))
* **cq:** per-source skill counts and (source, project) grouping in projects ([dc4a5f4](https://github.com/technicalpickles/cq/commit/dc4a5f49fa006d4bb11a75b463f6dadd5ed84af4))
* **cq:** scope sync per source so project-scoped syncs tag the right source ([ba6db5b](https://github.com/technicalpickles/cq/commit/ba6db5b3e2a9597ff837ec701dd7d7f5f70e9bd4))
* **deps:** pin duckdb to =1.10501.0 ([ef7b991](https://github.com/technicalpickles/cq/commit/ef7b991e4f94f1d4ee2ec8dfb21751e51ca8ecd7))
* embed JSON objects in --json output instead of double-encoding ([928cc91](https://github.com/technicalpickles/cq/commit/928cc91a25a3ebbbac023c976af7b0db6087d3e2))
* filter XML noise from first_user_message in sessions view ([3b1b40f](https://github.com/technicalpickles/cq/commit/3b1b40fe8e4cc04edd45a3a686c228ab63374c3c))
* handle HugeInt and other DuckDB value types in output ([58a4ca8](https://github.com/technicalpickles/cq/commit/58a4ca8c9c142feb5232988d14c396695ba04b8b))
* improve progress messages and README completeness ([d2393b9](https://github.com/technicalpickles/cq/commit/d2393b9858a1a400460f297fd5d47691f399ffb9))
* make cq projects always show all projects regardless of auto-scoping ([07b1a50](https://github.com/technicalpickles/cq/commit/07b1a50ba9863be50a5bddf947da90ccce656fdb))
* move indexer test module to end of file ([1716093](https://github.com/technicalpickles/cq/commit/1716093af18b19b5fdd2f11e670850730ae0a6b8))
* separate progress/errors (stderr) from data output (stdout) ([500d755](https://github.com/technicalpickles/cq/commit/500d755ee5eaaba9884dfcc887d3d886d8a5e137))
* **skill:** --since does not apply to cq sql ([0e1bda0](https://github.com/technicalpickles/cq/commit/0e1bda08fb020956702eb144081d9bbd883acfcd))
* use CREATE OR REPLACE VIEW for persistent DB compatibility ([6485a46](https://github.com/technicalpickles/cq/commit/6485a46b32c025222e93a2947440dc176cd80044))
* use parameterized queries instead of string interpolation ([0e3eebe](https://github.com/technicalpickles/cq/commit/0e3eebe123c53f65aa0a4d45029fc4bc4a6a30be))
