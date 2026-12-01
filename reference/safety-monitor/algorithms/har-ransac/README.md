# RANSAC for Display Safety Monitor

## Overview

RANSAC (Random Sample Consensus) serves as a **geometric verification layer**
within the Display Safety Monitor. It does not replace existing Computer Vision
(CV) algorithms; instead, it operates on top of them to ensure that detected
features conform to the expected geometric structure of a safety telltale.

While algorithms like Correlation Filters or Edge Detection analyze *what* is in
a Region of Interest (ROI), RANSAC analyzes *how* those features are spatially
arranged.

## Pipeline Integration

The RANSAC algorithm is integrated into the safety monitor pipeline through a
three-phase collaborative process:

### 1. Feature Extraction (Collaborative)

RANSAC operates on interest points rather than raw pixels. It leverages existing
detection logic to generate a "point cloud" from the ROI: * **Edge/Corner
Detection**: The monitor scans the ROI for high-gradient pixels (via Sobel) or
Harris corners. * **Data Representation**: Unlike `EdgeDetection`, which
simplifies results into a single "density" metric, the RANSAC task preserves the
exact coordinates of these features as a cloud of observed points.

### 2. Matching (Candidate Association)

Once observed points are extracted, the monitor attempts to align them with a
**Template Point Set** (a pre-defined geometric "skeleton" of the telltale): *
**Association**: Each point in the template is tentatively associated with its
nearest neighbor in the observed point cloud. * **Outlier Challenge**: Many
associations are naturally incorrect due to 3D background clutter, UI text, or
rendering noise. These are treated as outliers that RANSAC must filter.

### 3. Consensus (Model Estimation)

This phase iteratively isolates the correct transformation model from background
noise: * **Hypothesize**: The algorithm randomly samples a minimal subset of
matches (e.g., 3 pairs for an **Affine Model**). * **Test**: It calculates the
transformation (scale, rotation, translation) required to map the template to
these samples and determines how many *other* observed points land within a
threshold distance (the "inliers"). * **Consensus**: This process repeats
(typically 100 iterations). The model that produces the highest inlier count is
selected as the winning result.

## Design Advantages for Automotive Displays

### Occlusion Robustness

Standard Correlation Filters often fail if a telltale is partially obscured
(e.g., by overlapping text or UI elements). RANSAC can maintain detection if a
significant percentage (e.g., 60-70%) of the geometric structure remains
visible, as it only requires a consensus among the remaining valid points.

### Support for Geometric Distortion

Modern 3D cockpit displays often render telltales on curved virtual surfaces or
with perspective-induced scaling. * **Affine Support**: The implementation
includes an Affine transformation model, allowing the monitor to verify
telltales even when they are rotated or scaled (e.g., a 1.2x scale increase on a
curved digital cluster). * **Flexibility**: Static pixel checks would fail in
these scenarios, but RANSAC confirms the identity of the icon despite the
distortion.

### Noise Filtering

High-frequency background textures (such as "carbon fiber" patterns or complex
gradients) frequently trigger false positives in simple edge detectors. RANSAC
effectively ignores these random edges because they do not conform to the
specific geometric proportions of the safety icon.

## Algorithm Comparison Matrix

Algorithm              | Primary Role                    | Limitation
:--------------------- | :------------------------------ | :---------
**Color Check**        | Sanity check (color validation) | Cannot verify shape or structure.
**Template Match**     | Fine detail matching            | Vulnerable to scale, rotation, and occlusion.
**Edge/Corner Detect** | Structural presence             | Susceptible to high-frequency background noise.
**RANSAC Match**       | **Geometric verification**      | Higher CPU cost; requires feature extraction.

## Future Direction: The Detection Cascade

To optimize performance on targeted hardware (e.g., SAIL), these algorithms will
be deployed in a **Cascade**: 1. **Fast Path**: Execute low-cost Color and Edge
checks first. 2. **Verification Path**: Only trigger the computationally
intensive RANSAC or TFLite inference if the initial checks suggest a telltale is
likely present.
