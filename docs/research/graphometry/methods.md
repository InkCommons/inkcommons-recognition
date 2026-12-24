<!--
SPDX-FileCopyrightText: 2026 InkCommons contributors
SPDX-License-Identifier: MIT
-->

# Methods review: initial evidence, 2026-12-22

This table is a decision aid, not a claim that all methods were implemented or
licenses cleared. `Wasm` means the mathematical computation is feasible in Wasm,
not that a particular third-party package has been built or licensed for it.

| Method and primary reference | Input → definition/output | Assumptions and limitations | Evidence, implementation, license and Wasm |
| --- | --- | --- | --- |
| Delta-Lognormal, [Plamondon 1995](https://doi.org/10.1007/BF00202785) | Time and velocity; difference of lognormal responses models a rapid movement. | Model of rapid movements; fitting may be non-unique or fail; not a universal law for all handwriting. | Published model and experiments; no imported implementation, license not applicable to independently written math. Numeric fitting/Wasm unverified. |
| Sigma-Lognormal, [Plamondon and Djioua 2006](https://doi.org/10.1016/j.humov.2006.07.004) | Sum of timed velocity primitives with changing direction → planar path and velocity. | Reconstruction does not identify a unique motor plan; time origin, sample quality, initialization and local minima matter. | Cursive `main` `9fd5830` supplies an experimental forward model and synthetic chord adapter; MIT repository, not integrated here. [iDeLog](https://arxiv.org/abs/2401.15473) is a candidate inverse method; code/license and independent reproductions require review. Wasm forward feasible, inverse cost unmeasured. |
| Minimum jerk, [Flash and Hogan 1985](https://doi.org/10.1523/JNEUROSCI.05-07-01688.1985) | Time-parameterized path; minimize integral of squared third derivative. | Tested for reaching; endpoint constraints and sampling matter; not automatically a handwriting generator. | Published experimental comparison; no imported code/license. Numerical Wasm feasible. |
| Two-thirds power law, [Lacquaniti et al. 1983](https://www.ece.uvic.ca/~bctill/papers/mocap/Lacquaniti_etal_1983.pdf) | Reliable time and 2D trajectory; angular speed vs curvature, equivalently tangential speed proportional to curvature^(-1/3). | Empirical association, not a universal constraint; curvature near zero and derivatives of noisy samples are unstable. | Drawing experiments; no imported implementation/license. Wasm feasible after smoothing and missingness studies. |
| Dynamic time warping, [Sakoe and Chiba 1978](https://jeffe.cs.illinois.edu/teaching/compgeom/refs/Sakoe-Chiba-DTW.pdf) | Two sequences; minimum cumulative cost under monotone path constraints. | Cost, warping constraints and path normalization affect the result; no geometric correspondence is guaranteed. | `gesture/src/geometry.rs` already resamples and computes a bounded DTW for a particular use; MIT repository. Wasm-oriented Rust, but graphometry use unvalidated. |
| Procrustes / shape space, [Kendall 1984](https://doi.org/10.1112/blms/16.2.81) | Corresponding landmarks; quotient translation, rotation and often scale. | Requires meaningful correspondences; normalizing scale or orientation can remove meaningful handwriting variability. | Foundational shape-space analysis; no reusable dependency selected. Wasm feasible, validation pending. |
| Functional PCA, [Silverman 1995](https://doi.org/10.1111/j.2517-6161.1995.tb02055.x) | Aligned functional observations → mean and principal modes, potentially smoothed. | Requires curve registration and enough independent writers/sessions; alignment choice can erase timing variability. | Published methodology; no implementation or license selected. Browser computational budget unmeasured. |
| Fréchet distance, [Alt and Godau 1995](https://doi.org/10.1142/S0218195995000064) | Two polygonal curves; infimum over monotone reparameterizations of the maximum paired distance. | Sensitive to direction, endpoints and outliers; compare after an explicitly justified alignment. | Exact polygonal algorithm published; no implementation or license selected. Pure Wasm possible; performance unmeasured. |
| Elastic shape analysis, [Srivastava et al. 2011](https://doi.org/10.1109/TPAMI.2010.184) | Parameterized curves → square-root velocity representation and elastic shape distance, factoring chosen transformations. | Registration and quotient choices may suppress meaningful timing and orientation; zero-speed and closed curves require care. | Applied to non-handwriting curve data in the paper. No implementation or license selected; Wasm cost unmeasured. |
| Fourier descriptors, [Zahn and Roskies 1972](https://doi.org/10.1109/TC.1972.5008949) | Closed planar curve → Fourier coefficients of a normalized cumulative-angle function. | The published closed-curve formulation is not directly applicable to arbitrary open strokes; sampling and start point matter. | Demonstrated for closed curve description/synthesis; no implementation or license selected; Wasm numerical transforms feasible. |
| Maximum mean discrepancy, [Gretton et al. 2012](https://www.jmlr.org/papers/v13/gretton12a.html) | Two sets of feature vectors; difference between kernel mean embeddings yields a two-sample statistic. | Depends on kernel and bandwidth; dependence among strokes from one writer invalidates naive independent-sample inference. | Published two-sample methodology, not proof of handwriting fidelity. No dependency or license selected; Wasm feasible for bounded samples, computational budget unmeasured. |
| Conditional sequential synthesis, [Graves 2013](https://arxiv.org/abs/1308.0850) | Text plus a sequence model → sampled pen trajectory conditioned on text. | May memorize training sequences; text alignment, sample coverage, conditioning and approved training data matter. | Demonstrated handwriting synthesis; no implementation or weights adopted, license not established. Browser/runtime feasibility not evaluated. |
| Learned style/content model, [Aksan et al. 2018](https://files.ait.ethz.ch/projects/deepwriting/deepwriting_chi18.pdf) | Annotated online handwriting and text → latent-conditioned trajectory and editing. | Dataset, privacy, writer overlap and reproducibility constrain use; a style transfer example is not evidence of population representativeness. | DeepWriting data terms in the registry require review; no code or weights adopted. Wasm feasibility not established. |

KDE, mixtures,
copulas, hierarchical models, raster skeletons, distribution distances and
statistical handwriting synthesis remain to be surveyed against primary sources
and suitable licensed implementations. Existing software, datasets, licenses,
training restrictions and Wasm feasibility must be recorded before adoption.
Do not treat this partial table as completion of the requested literature review.

InkML channels and clocks are defined by their contexts and references, not by
field names alone: see the [W3C InkML Recommendation](https://www.w3.org/TR/InkML/).
A normalized F channel is not a physical pressure measurement without calibration.
