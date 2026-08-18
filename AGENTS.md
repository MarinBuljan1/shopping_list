# Rust Project Development Rules

Follow these rules when writing or modifying this Rust project.

## General priorities

1. Prefer clear, boring, explicit Rust over clever, overly concise, or highly abstract Rust.
2. Optimise for code that can be understood locally without tracing through many files or abstraction layers.
3. Do not refactor unrelated code while implementing a feature.
4. Follow the existing project conventions unless they conflict with correctness or these rules.
5. Keep implementations as simple as the current requirements allow. Do not design speculative flexibility for imagined future requirements.

## Functions and control flow

6. Each function should perform one coherent task at one consistent level of abstraction.
7. Prefer functions under approximately 30 lines. Review functions over 40 lines for possible decomposition, but never split a function solely to satisfy a line limit.
8. Extract a function only when doing so names a meaningful concept, hides real complexity, separates a side effect, enables useful testing, reduces nesting, or supports genuine reuse.
9. Do not create trivial pass-through wrapper functions.
10. High-level workflow functions should read as a clear sequence of meaningful operations.
11. Prefer guard clauses, `?`, and early returns over deeply nested conditionals.
12. Avoid more than three levels of nesting where practical.
13. Use `match` when the alternatives are important to understanding the behaviour. Do not replace a clear `match` with obscure combinators merely to reduce line count.
14. Use iterator chains for simple, readable transformations. Break long or nested iterator chains into named intermediate values or ordinary loops.

## Naming and code organisation

15. Use descriptive names for functions, variables, types, enum variants, modules, and fields.
16. Avoid unexplained abbreviations and vague names such as `data`, `item`, `manager`, `helper`, `util`, `handler`, or `process` when a more precise name is available.
17. Function names must reveal significant side effects.
18. Keep modules focused on one domain concept or closely related responsibility.
19. Avoid files that mix business logic, database operations, HTTP handling, formatting, and unrelated utilities.
20. Do not create architectural layers that only forward calls without adding meaning, policy, transformation, or isolation.

## Rust types and domain modelling

21. Use structs and enums to represent meaningful domain concepts.
22. Prefer domain-specific types and newtypes over passing primitive strings, integers, or UUIDs everywhere.
23. Use enums instead of multiple booleans when representing states, modes, or alternatives.
24. Design types so that invalid states are difficult to construct where doing so remains reasonably simple.
25. Keep struct fields private unless external access is genuinely required.
26. Add constructors or validated conversion functions when a type has invariants.
27. Do not create a type merely to wrap another type unless the wrapper adds meaning, validation, safety, or a useful interface.

## Ownership, borrowing, and cloning

28. Prefer straightforward ownership over complicated borrowing.
29. Borrow values when the ownership relationship is simple and local.
30. Do not introduce complex explicit lifetimes solely to avoid inexpensive clones.
31. Small or infrequently cloned values may be cloned when it materially simplifies ownership, asynchronous code, or interfaces.
32. Do not use cloning to conceal poor ownership design or clone large values without considering the cost.
33. Avoid unnecessary shared mutable state.
34. Keep mutation local and obvious. Prefer constructing new values over mutating data across distant parts of the program.
35. Do not use `Rc<RefCell<_>>`, `Arc<Mutex<_>>`, or similar shared-state tools unless shared ownership or mutation is genuinely required.
36. When shared state is required, keep its scope narrow and document the concurrency assumptions.

## Parameters and return values

37. Prefer no more than four function parameters.
38. When several parameters form one coherent concept, group them into a clearly named struct.
39. Do not hide unrelated parameters inside vague `Context`, `Options`, or `Config` structures.
40. Avoid positional boolean parameters. Use enums, named configuration fields, or separate functions.
41. Give every function a clear and consistent return type.
42. Use `Option<T>` only when absence is an expected and meaningful result.
43. Use `Result<T, E>` when an operation can fail in a way the caller should handle.
44. Do not return inconsistent representations of success, absence, and failure.

## Error handling

45. Do not use `unwrap()` or `expect()` in production paths unless the invariant is genuinely guaranteed and documented.
46. `expect()` messages must explain the violated invariant rather than merely saying that an operation failed.
47. Prefer propagating errors with `?` when the current function cannot add useful handling.
48. Add context to errors at boundaries where it helps identify which operation failed.
49. Prefer typed domain errors in core logic when callers need to distinguish failure cases.
50. Broad application-level error types are acceptable at outer boundaries when detailed matching is unnecessary.
51. Do not use plain strings as structured errors when meaningful error variants are appropriate.
52. Do not silently discard errors.
53. Logging an error does not count as handling it unless continuing is intentional and safe.
54. Clearly document retry, fallback, partial-success, and failure behaviour.

## Traits, generics, and abstractions

55. Prefer concrete types until multiple real implementations or a genuine testing boundary justifies abstraction.
56. Do not introduce a trait for a type that has only one implementation unless the trait provides a clear architectural benefit.
57. Keep traits small and centred on one coherent capability.
58. Avoid large “god traits” that combine unrelated operations.
59. Avoid generic code when concrete code is simpler and sufficient.
60. Keep generic bounds narrow and close to where they are needed.
61. Avoid deeply nested generic types and complicated trait bounds unless the problem genuinely requires them.
62. Do not use macros when a function, type, or small amount of repetition would be clearer.
63. Do not imitate class-heavy architecture from Java, C#, or similar languages. Use Rust modules, functions, structs, enums, and traits only where they add clear value.
64. Do not introduce factories, registries, dependency-injection frameworks, or plugin systems before the project has real cases that require them.

## Side effects and boundaries

65. Separate pure calculations and business rules from database, filesystem, network, clock, randomness, and user-interface operations.
66. Keep external side effects near clear application or infrastructure boundaries.
67. Pass external dependencies explicitly when doing so improves testing and clarity.
68. Do not create a trait abstraction around every dependency automatically.
69. Make transaction boundaries, network calls, database writes, and spawned tasks visible in the surrounding code.
70. Avoid functions whose names suggest reading but which also modify state.

## Async and concurrency

71. Use asynchronous code only for operations that benefit from it, primarily I/O.
72. Do not hold mutex or read/write-lock guards across `.await` unless it is demonstrably safe and necessary.
73. Avoid spawning detached tasks without a clear owner, cancellation strategy, and error-handling plan.
74. Make task lifecycle and shutdown behaviour explicit.
75. Avoid unnecessary `Arc` usage. Use it only when values genuinely require shared ownership across tasks or threads.
76. Prefer message passing or isolated ownership where it is simpler than shared mutable state.
77. Document ordering, cancellation, retry, and concurrency assumptions when they affect correctness.

## Unsafe code

78. Do not introduce `unsafe` unless the task genuinely cannot be solved suitably with safe Rust.
79. Keep every unsafe block as small as possible.
80. Wrap unsafe implementation details behind a safe interface.
81. Document the safety invariants immediately beside every unsafe block.
82. Explain why the invariants hold and who is responsible for maintaining them.
83. Add focused tests around unsafe boundaries.
84. Do not expand an existing unsafe area without a clear reason.

## Comments and documentation

85. Comments should explain why code exists, which constraint it satisfies, or why an apparently simpler approach is unsuitable.
86. Do not write comments that merely restate the code.
87. Document public APIs and important domain types.
88. Document panics, safety requirements, important errors, and non-obvious side effects.
89. Keep documentation concise and update it whenever behaviour changes.
90. Record surprising external-system behaviour, compatibility workarounds, and important business rules near the affected code.

## Testing

91. Keep pure business logic independently testable.
92. Test observable behaviour rather than private implementation details.
93. Add tests for normal cases, boundaries, expected failures, and previously discovered bugs.
94. Use integration tests for important behaviour across module or application boundaries.
95. Do not introduce excessive mocking when a simple fake, in-memory implementation, or direct test is clearer.
96. Test error variants and state transitions when they are part of the function’s contract.

## Tooling and quality checks

97. The project uses `cargo watch` for continuous development. Prefer workflows compatible with it.
98. Use `cargo check` for fast compile/type-check feedback while actively editing code.
99. Use `cargo test` to verify behaviour after implementing or modifying functionality.
100. Write or update tests when changing functionality so that `cargo test` reflects the expected behaviour.
101. Format all Rust code with `cargo fmt`.
102. Use `cargo clippy --all-targets --all-features` as a linting and readability check before considering work complete.
103. Address relevant Clippy warnings. Do not silence Clippy warnings automatically; fix the cause or add a narrowly scoped allowance with a written reason.
104. Keep compiler warnings enabled and do not introduce new warnings.
105. Prefer dependencies from the standard library when they solve the problem clearly.
106. Do not add a new crate without explaining why it is needed and checking whether the project already has an appropriate dependency.
107. When suggesting development commands, prefer `cargo watch` patterns such as `cargo watch -x check` for fast feedback or `cargo watch -x test` for continuous test runs.

## Before completing a change

108. Review the resulting code for unnecessary abstractions, wrappers, clones, shared state, and indirection.
109. Check that ownership and error behaviour can be understood from the relevant function signatures.
110. Check that the main execution path can be followed without jumping through unnecessary files.
111. Identify any function over 40 lines, module with mixed responsibilities, complicated lifetime, broad trait, or deeply generic signature and simplify it where practical.
112. Summarise the files changed, the important design decisions, and any remaining risks.
