# Study Planner

Open **Study Planner** under Resources on Home. Select a test and enter the
study assumptions. A priori planning returns the smallest supported sample at
the requested power. For balanced groups it searches whole participants per
group and reports both total and per-group sample size. The results include
achieved power and test details, with CSV export. A power curve is available for selected designs.

## Group comparisons and SEM

| Design | Planning inputs | Calculation |
| --- | --- | --- |
| One-way ANOVA | Number of equal-sized groups and Cohen’s f | Omnibus noncentral F test of group means. |
| One-way ANCOVA | Number of equal-sized groups, covariate count and adjusted Cohen’s f | Fixed-effects noncentral F test of group differences conditional on covariates. Numerator df is groups − 1, residual df is N − groups − covariates, and noncentrality is Nf². |
| One-way MANOVA | Number of equal-sized groups, outcome count and population Wilks’ lambda | Rao’s Wilks F transformation with O’Brien–Shieh noncentrality. |
| Balanced factorial ANCOVA | Total design cells, tested effect df, covariate count and adjusted f | Tests the specified main effect or interaction. Residual df is N − cells − covariates. |
| MANOVA main effect or interaction | Total design cells, outcome count, tested effect df and contrast-specific population Wilks’ lambda | Tests the selected contrast across balanced design cells. |
| Repeated-measures MANOVA | Groups, outcomes per occasion, occasions and effect-specific population Wilks’ lambda | For a within-subject effect or interaction, each outcome contributes occasions − 1 contrasts. The between-group test uses each outcome averaged across occasions. |
| One-way MANCOVA | Same inputs as MANOVA, plus covariate count | The same Wilks transformation for the adjusted group effect. Covariates reduce the residual degrees of freedom. |
| CB-SEM | Positive model degrees of freedom, null RMSEA and a larger alternative RMSEA | MacCallum–Browne–Sugawara asymptotic upper-tail close-fit test. The null and alternative use noncentrality (N − 1) × df × RMSEA². Null RMSEA of zero gives an exact-fit null. |
| PLS-SEM | Smallest absolute standardized path coefficient of interest | Kock–Hadaya inverse square root approximation for a prespecified direction. Approximate power is Φ(\|β\|√N − z₁₋α). |

ANCOVA and MANCOVA assume common slopes across groups and independent
observations. ANCOVA uses an effect conditional on the planned covariates. For
balanced groups with group membership orthogonal to covariates, this is the
standard deviation of adjusted group means divided by the common residual
standard deviation. MANOVA and MANCOVA assume a common positive-definite
residual covariance matrix and use a population Wilks’ lambda for the group
effect. The multivariate planner uses Rao’s scale `s`, with
`f² = exp(−ln(Λ)/s) − 1` and noncentrality `N × s × f²`. The one-way designs
cover the between-subjects omnibus group effect. Factorial effects, repeated
measures and unequal allocation need other designs.

CB-SEM power addresses global model fit. Identification, estimation
stability and individual parameter power require separate consideration.
PLS-SEM uses a normal approximation for a single prespecified directional path
and does not model the rest of the measurement or structural specification.
Allow separately for unusable observations and attrition.

The CB-SEM, PLS-SEM, ANCOVA, MANOVA and MANCOVA designs support a priori planning.
See [MacCallum, Browne and Sugawara (1996)](https://www.statpower.net/Content/312/Handout/MacCallumBrowneSugawara96.pdf),
[Kock and Hadaya (2018)](https://cits.tamiu.edu/kock/pubs/journals/2018/Kock_Hadaya_2018_ISJ_SampleSizePLS.pdf)
and [Faul et al. (2007), Table 5](https://link.springer.com/content/pdf/10.3758/BF03193146.pdf).

## Other test families

- **Multiple regression:** overall or incremental F test with Cohen’s f².
  For an overall test, set the number tested equal to the total number of
  predictors. For an incremental test, enter the number added to the model.
- **Independent t-test:** pooled-variance t test with Cohen’s d and a group
  allocation ratio.
- **One-sample and paired t-tests:** Cohen’s d. For paired data, use the
  difference mean divided by the standard deviation of paired differences.
- **One-sample and independent-means z-tests:** standardized difference in
  means with known standard deviations.
- **Chi-square goodness of fit or independence:** Cohen’s w and test degrees
  of freedom using the asymptotic noncentral chi-square distribution.

These tests and one-way ANOVA also offer post hoc power, sensitivity,
criterion and compromise analyses. The t- and z-tests support one- and
two-sided alternatives. A one-sided calculation assumes the effect is in the
prespecified direction.


## Additional planning designs

One- and two-sample Hotelling T² use the Mahalanobis distance between mean vectors. Independent-group correlation comparison uses the signed difference between Fisher-transformed correlations. Point-biserial planning uses the absolute population correlation. For independent variances, enter the group 1 variance divided by the group 2 variance. For one variance, divide the alternative variance by its null value.

Factorial ANOVA uses the total design cell count and the degrees of freedom of the tested contrast. Repeated-measures ANOVA offers between-subjects, within-subjects, and interaction tests. Specify the number of repeated measurements and their correlation. Within-subjects and interaction tests also use the nonsphericity correction. These designs and the Hotelling, correlation and variance procedures support all five planner modes. Variance sensitivity reports the detectable ratio above one.

Exact one-proportion and sign tests support a priori, post hoc and sensitivity calculations. Enter a signed probability difference or select the direction for sensitivity. Sign-test sample sizes count non-tied pairs. The report shows attainable alpha and inclusive rejection counts. Two-sided tests allow equal tail budgets, minor-tail-first allocation, or adjustment toward the closest attainable alpha below the nominal level.

The effect-size calculator accepts correlations, variances, mean differences and SDs, partial eta-squared, or full and reduced R² as applicable to the selected design.


Wilcoxon signed-rank planning accepts one-sample shifts or shifts of paired differences. Mann–Whitney planning accepts two independent group sizes or an allocation ratio. All three use the Lehmann normal approximation with normal, logistic, Laplace or uniform standardized parent distributions and optional continuity correction. Their five planning modes assume continuous data and a location shift. For paired designs, enter the effect and distribution of the within-pair differences.

McNemar planning accepts the proportion of discordant pairs and their odds ratio. A priori and post hoc modes use either the unconditional distribution of the discordance count or a fixed-count approximation. The result includes achieved power and actual alpha. Two-sided designs offer the same three tail allocations as the exact sign test.

For two independent binary groups, Fisher’s exact test accepts the expected event probability in each group. Specify both group sizes for achieved power or an allocation ratio and target power to find the first qualifying total through 1,000.

For correlation planning, select exact Pearson for a single population correlation, dependent correlations for multiple measurements from the same participants, or tetrachoric for a pair of dichotomized latent normal variables. The tetrachoric calculation requires both marginal probabilities. Random-predictor multiple regression accepts the hypothesized and alternative population R² separately.

For comparing intercepts of parallel lines, enter both groups’ predictor means and SDs, their common residual SD and the expected absolute intercept difference. For regression slope planning, specify the predictor and outcome SDs for one group or the common residual SD and both predictor SDs for two groups. Logistic and Poisson planning accept an odds ratio or rate ratio, a predictor distribution and its parameters, the baseline probability or rate, and R² with other predictors. Poisson planning also accepts mean exposure. The selected approximation and predictor settings are included in CSV exports.

For comparing independent proportions, choose the z test to plan with a pooled or unpooled variance and optional continuity correction. Sensitivity estimates group 2’s detectable event probability while holding group 1 fixed. For the conditional exact test, the two-sided table ordering can use Fisher probability, Pearson χ² or the likelihood ratio. The choice can change achieved power in small samples.

Balanced one-way ANCOVA and the Wilks-based MANOVA and MANCOVA designs support all five planning modes. Sensitivity for Wilks-based designs returns the largest detectable population Wilks’ lambda at the specified sample size.

Use the independent-proportions unconditional exact test to specify a null risk difference, including zero. Enter both anticipated probabilities and choose one or two tails. The results give achieved power and an upper bound on attained alpha across feasible null probabilities. Post hoc calculations support up to 200 participants per group. A priori exact search supports total sizes through 120.

For Mann–Whitney, the relative SD is the group 2 SD divided by the group 1 SD under the alternative. The standardized shift uses the group 1 SD. The relative-efficiency method uses equal scales. Logistic and Poisson sensitivity return the detectable odds or rate ratio in the chosen direction.

The unconditional two-proportion planner accepts risk differences, risk ratios and odds ratios in the null hypothesis. An optional total-N cutoff switches to a normal approximation above the cutoff. For MANOVA and MANCOVA, select Wilks’ lambda, Pillai’s trace or a Hotelling–Lawley variant, then choose a power approximation and enter the corresponding population statistic.

Use **Distribution calculator** to compute tail probabilities or quantiles. After an a priori or post hoc analysis, **Plot custom sample sizes** compares power at up to 12 total sample sizes. Balanced models require each total to divide evenly among groups.

To compare assumptions on the same plot, choose a series parameter under **Plot custom sample sizes** and enter up to five values. CSV export includes the series and its sample-size points.

Signed-rank and rank-sum planning offer relative-efficiency approximations and direct rank moments. Signed-rank manual input includes the joint sign and sum probability. Choose the expected-information Wald option or expected-response likelihood-ratio option for a noncentral chi-square power approximation in logistic and Poisson regression. The likelihood-ratio option uses an intercept-only reduced model.

Random-predictor regression offers its exact sampling distribution and the Lee three-cumulant F approximation. Tetrachoric power offers a bivariate-normal Wald method and the Bonett–Price approximation.
