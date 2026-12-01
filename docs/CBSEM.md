# Covariance-based structural equation modeling

Create a **CB-SEM** model in a study with a dataset. Add common factors, attach reflective indicators, and connect factors with directed structural paths. Use **Covariance** to drag between two exogenous factors or select them one at a time. The calculation dialog can also estimate all exogenous covariances. The first indicator per factor sets its scale. A single indicator fixes its error variance to zero, which assumes it measures the factor without error.

| Calculation | StatSEM implementation |
| --- | --- |
| CB-SEM | Normal-theory ML for continuous recursive common-factor models, including CFA. Uses covariance divisor N, analytic covariance derivatives, BFGS with a backtracking line search, and expected information for standard errors. Reports fit indices, standardized and unstandardized parameters, covariance and correlation matrices, direct and indirect effects, R², standardized and unstandardized alpha, omega, AVE, HTMT, Fornell–Larcker and Mardia’s large-sample tests. |
| Bootstrap | Seeded case resampling with percentile and bias-corrected percentile intervals at 95%. Reports replicate failures and withholds intervals below 90% successful fits. |
| Multigroup analysis | Fits configural and equal-loading models, then an equal-loading and equal-structural-path model. Reports omnibus normal-theory likelihood-ratio tests plus unconstrained path estimates per group. |
| Measurement invariance | Joint CFA with configural, metric, scalar and strict stages. Scalar shares indicator intercepts and estimates latent means in non-reference groups. Strict also shares indicator error variances. |
| Model comparison | Fits two saved specifications to the same indicators and cases. Reports likelihood AIC and BIC. Tests a nested model when the parameter-subset relation is established. |
| Multigroup model comparison | Compares two specifications with independently fitted group parameters and joint likelihood summaries. |
| PCA | Unrotated correlation PCA for all model indicators and within each factor with multiple indicators. Reports eigenvalues, weights, loadings, KMO/MSA and Bartlett’s test when available. |

Missing codes and incomplete rows are handled before estimation. The analysis setup allows excluding incomplete rows or requiring complete data. PCA uses one listwise sample across the whole model. Group analyses take a categorical dataset column and fit between two and eight observed groups. Failed numerical fits, boundary estimates and locally underidentified solutions produce errors rather than reportable estimates.

## Verification

- Corporate Reputation, SmartPLS 4.1.1.8, 344 cases. The fixture contains the covariance of the indicator rows supplied in the report, without individual records. Disable automatic exogenous covariance and leave COMP and LIKE uncorrelated. Tests check all five structural estimates, one specific indirect effect, CUSA R², degrees of freedom, chi-square, baseline chi-square, CFI, TLI, RMSEA and its interval, GFI, AGFI, PGFI, and discrepancy-based AIC and BIC.
- The observed-variance-standardized SRMR is 0.232730 for Corporate Reputation, consistent with lavaan. The supplied SmartPLS report gives 0.232639. StatSEM reports normal-theory z tests. Likelihood-based AIC/BIC and their offsets relative to the saturated model have separate labels because the supplied SmartPLS export reports the latter.
- The Holzinger–Swineford fixtures are sample moments derived from lavaan’s example data. Tests check single-group CFA and all four measurement invariance stages, plus equal-loadings and equal-path multigroup models. Reference group fits were generated with lavaan 0.7-3. See [CFA output](https://lavaan.ugent.be/tutorial/inspect.html) and [multiple-group syntax](https://lavaan.ugent.be/tutorial/groups.html).
- Native endpoint tests save and reload each of the seven analysis types with its dataset and diagram. Seeded bootstrap and PCA also have numerical tests.

The seven registered calculation families have supported workflows. Full SmartPLS report and settings parity remains open. In particular, factor score methods, modification indices, general user-defined parameter constraints and mean structures outside invariance, robust or categorical estimators, FIML, and additional bootstrap variants are outside this implementation.
