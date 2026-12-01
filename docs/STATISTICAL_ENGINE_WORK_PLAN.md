# Statistical engine work plan

The order is intentional: make data and failures truthful, validate the existing methods, then add analyses. This plan is a work tracker; it does not claim statistical correctness or SmartPLS parity.

## 1. Data handling and execution integrity

- [x] Reject pairwise, EM and kNN selections in the PLS pipeline until their actual semantics are implemented; do not silently substitute another method.
- [x] Preserve the complete-data requirement in MGA; prevent the UI from offering pairwise deletion as if it were implemented.
- [x] Prevent PLSpredict and blindfolding from silently treating missing observations differently from the requested treatment.
- PCA and CTA now honor configured missing codes, disclose per-construct complete-case counts, and reject unsupported missing treatments; CTA rejects missing indicator columns.
- Bootstrap now keeps observation-weight columns during resampling and reports failed and explicitly nonconverged outer samples. The adequacy policy, intermediate stages, nested samples, UI warnings and all resampling methods still require validation.
- Bootstrap drops incomplete parameter sets and leaves test statistics and p-values undefined when the standard error is effectively zero; MGA rejects missing weights, loadings and paths rather than replacing them with zero.
- Blindfolding rejects missing-data mean replacement until its treatment can be validated, checks data shape and missing columns, and rejects missing model estimates or explicitly nonconverged rounds.
- The PLS pipeline validates observation weights, applies weighted mean replacement, rejects constant indicators and computes weighted R² and f² using weighted sums of squares; weighted R² is tested against replicated integer-weight observations.
- Weighted inner regressions, construct and indicator correlations, cross-loadings and HTMT are checked against a multi-construct dataset expanded by integer weights.
- PLSpredict rejects unvalidated preprocessing and observation weights, missing scores and explicitly nonconverged training models.
- [ ] Audit and test every analysis path for column mapping, missing codes, weights, grouping, training/holdout isolation and persisted effective settings.
- [ ] Detect invalid, all-missing, constant and non-finite indicators with clear diagnostics; confirm weighted preprocessing and missing-value rules.
- [ ] Report estimator nonconvergence, rank/conditioning and numerical failures; eliminate silent fallbacks to different estimators.
- [ ] Track failed and nonconverged bootstrap/permutation replicates with a documented success policy and reproducible seeds.

## 2. Validate existing PLS analyses

- [ ] Assemble versioned reference datasets and independently derived results, including model specification, effective options, sample counts, seeds and full precision. Compare intermediate calculations and failure cases, not just final rounded reports.
- [ ] Validate standard PLS: measurement modes, inner weighting, fixed weights, normalization, convergence, paths, effects and collinearity. Compare the recovered SmartPLS convergence definition before changing compatibility behavior.
- Fixed predefined indicator weights now remain fixed during iteration; a regression test checks their relative values. Other weighting and convergence behavior still requires independent validation.
- Inner-weight and Mode B least-squares failures now propagate as errors instead of silently switching to correlation or covariance weighting. Rank-deficiency and VIF diagnostics still require review.
- VIF uses observation weights when present and reports perfect or numerically indistinguishable collinearity as unavailable with a diagnostic, rather than capping it at a finite value. Adjusted R² preserves negative values and is unavailable for weighted runs pending a specified degrees-of-freedom convention.
- PLSc reports reliability-correction substitutions and correlation caps, and propagates path solver failures. Fit geodesic discrepancy is unavailable for invalid eigenvalues instead of silently returning zero; an independent positive-definite matrix test and singular case cover this behavior. PLSc's correction equations still need independent validation.
- Negative Cronbach alpha and improper rho_A are no longer silently clamped. Single-indicator alpha, formative reliability and HTMT without adequate reflective indicator pairs are unavailable; single-item reliability/AVE assumptions and improper estimates appear in diagnostics. A hand-calculated negative-alpha fixture covers the change.
- HCM, MICOM and OTG panels no longer substitute fixed example values for missing quality measures, confidence intervals or error-rate settings; missing MICOM conclusions are not presented as established invariance. Rendering tests cover missing-result handling.
- Mediation bootstrap now receives the original model settings, including missing-data policy and consistent estimation. Unavailable inferential values remain null and do not trigger a classification; Sobel tests respect the chosen alpha and require nonzero uncertainty. Further independent mediation and simulation validation remains open.
- [ ] Validate PLSc, loadings, alpha, rho-A, composite reliability, AVE, HTMT and model fit, including single-item, formative and improper solutions.
- [ ] Validate bootstrap intervals and tests, sign handling and failed samples; verify MGA, MICOM and CTA with independent references and simulation.
- [ ] Validate blindfolding, PLSpredict/CVPAT, IPMA, mediation, moderation, higher-order models, nonlinear effects, copula and NCA against method-appropriate independent references.
- [ ] Verify UI → API → calculation → persisted results → report, including reproducibility and user-visible warnings. Numerical agreement with SmartPLS is evidence of compatibility, not proof of correctness.

## 3. Add missing analyses after validation gates

- [ ] Specify and validate ordinal PLS and ordinal bootstrap, including mixed scales, sparse categories and correlation estimation.
- [ ] Specify and validate FIMIX-PLS and PLS-POS, including initializations, convergence, segment stability and complete results.
- Ordinal prototype: `ordinal.rs` estimates mixed Pearson/polychoric/polyserial matrices and rejects non-positive-definite results without repair. `ordinal_pls.rs` estimates restricted Mode A/B path, factor and centroid models, R², and alpha/composite reliability/AVE based on latent-response correlations. A separate seeded percentile bootstrap re-estimates correlations per draw and reports failures; both are exposed in the app as experimental. Binary closed-form cases and continuous-data parity are tested. Observation scores, model fit, rho_A, HTMT, PLSc, BCa and studentized bootstrap are not available; broad ordinal simulation and independent-software validation remain open.
- FIMIX prototype: `fimix.rs` contains joint conditional-Gaussian mixture regression over multiple structural equations, with shared memberships, multiple starts and convergence diagnostics. A restricted fixed-overall-score model wrapper and saved endpoint are exposed in the app as experimental. It is not yet a complete or independently validated FIMIX-PLS implementation.
- POS prototype: `pos.rs` includes a bounded PLS model-level single-observation search that re-estimates segment models to improve the sum of segment endogenous R², plus an earlier fixed-score SSE primitive. Its saved endpoint is exposed in the app as experimental. It is not a complete PLS-POS implementation: published distance-based initialization and candidate ordering, broader diagnostics and independent validation remain open.
- Method references: Schuberth, Henseler and Dijkstra, [Partial least squares path modeling using ordinal categorical indicators](https://pmc.ncbi.nlm.nih.gov/articles/PMC5794891/); Cantaluppi, [A Partial Least Squares Algorithm Handling Ordinal Variables](https://publires.unicatt.it/en/publications/a-partial-least-squares-algorithm-handling-ordinal-variables-also-10/); Becker et al., [PLS-POS appendix](https://misq.umn.edu/skin/frontend/default/misq/pdf/appendices/2013/V37I3_Appendices/BeckerRaiRingleAppendices.pdf). Validate segmentation behavior against the underlying FIMIX and POS literature.
- [ ] Review other missing SmartPLS options and result fields against the archived mapping; distinguish necessary PLS features from separate CB-SEM, GSCA and regression products.
- [ ] Deliver each analysis with model validation, backend, UI, persisted results, diagnostics, references and independent tests together.

## 4. Performance and release gates

- [ ] Profile release builds on representative PLS and resampling workloads; reduce data copies and bound memory/worker use without changing statistical semantics silently.
- [ ] Verify numerical providers per platform, record benchmark hardware and workload, and repeat numerical and end-to-end validation after optimization.

Current implementation and priorities should be reassessed as tests reveal issues; a checked item is limited to the behavior and tests described, not a blanket certification of the engine.

## Moderated PLS bootstrap benchmark

Full estimates retain moderation diagnostics and expanded data for the initial
fit. Resample fits skip effect-size refits and avoid assembling expanded data
that inference does not consume. They still extract simple slopes, conditional
effects and the other complete-mode bootstrap parameters.

The table gives the median of three release-mode runs on an Apple M2. Each
run fits 100 identical seeded resamples of 400 rows with four reflective
constructs and three indicators per construct. The reference performs full
moderation diagnostics on each resample, with fit indices disabled in both
paths. Each run checks exact equality of the extracted parameters.

| Moderation method | Moderators | Full diagnostics | Optimized | Speedup |
| --- | ---: | ---: | ---: | ---: |
| Two-stage | 1 | 0.517 s | 0.385 s | 1.34× |
| Two-stage | 2 | 1.179 s | 0.457 s | 2.58× |
| Product indicator | 2 | 0.990 s | 0.463 s | 2.14× |
| Orthogonalizing | 2 | 1.144 s | 0.543 s | 2.11× |

Run again with `cargo test --locked --release --manifest-path backend-rust/Cargo.toml --lib benchmark_moderated_bootstrap_replicates -- --ignored --nocapture`.
