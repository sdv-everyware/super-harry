# Copyright (C) 2026 The Android Open Source Project
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#      http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.
"""Train a simple TFLite model for telltale detection."""

import argparse
import glob
import os

# pylint: disable=import-error
import numpy as np
from PIL import Image
import tensorflow as tf

# pylint: enable=import-error


def create_model(input_shape):
    """Create seq sequential CNN model."""
    model = tf.keras.models.Sequential(
        [
            tf.keras.layers.InputLayer(input_shape=input_shape),
            # First Block
            tf.keras.layers.Conv2D(
                32, (3, 3), activation="relu", padding="same"
            ),
            tf.keras.layers.MaxPooling2D((2, 2)),
            # Second Block - Learn more complex features
            tf.keras.layers.Conv2D(
                64, (3, 3), activation="relu", padding="same"
            ),
            tf.keras.layers.MaxPooling2D((2, 2)),
            tf.keras.layers.Flatten(),
            tf.keras.layers.Dense(64, activation="relu"),
            # Output: 1 neuron with sigmoid activation (probability 0.0 - 1.0)
            tf.keras.layers.Dense(1, activation="sigmoid"),
        ]
    )

    model.compile(
        optimizer="adam", loss="binary_crossentropy", metrics=["accuracy"]
    )
    return model


def generate_background(shape):
    """Generate a synthetic solid background or a noise canvas."""
    # 50% chance of solid color, 50% chance of noise
    if np.random.rand() > 0.5:
        # Solid color
        color = np.random.randint(0, 256, (1, 1, 3), dtype=np.uint8)
        bg = np.ones(shape, dtype=np.uint8) * 255  # initialize opaque
        # Broadcast color to the whole image
        bg[:, :, :3] = color
        return bg
    else:
        # Noise
        bg = np.random.randint(0, 256, shape, dtype=np.uint8)
        bg[:, :, 3] = 255  # Ensure opaque alpha
        return bg


def overlay_image(canvas, img_arr, input_shape):
    """Overlay PNG icon on top of canvas with positioning jitter."""
    target_h, target_w, _ = input_shape
    img_h, img_w = img_arr.shape[:2]

    pad_y = (target_h - img_h) // 2
    pad_x = (target_w - img_w) // 2

    # Add some slight position jitter (e.g., +/- 2 pixels) for robustness
    jitter_x = np.random.randint(-2, 3)
    jitter_y = np.random.randint(-2, 3)

    start_y = np.clip(pad_y + jitter_y, 0, target_h - img_h)
    start_x = np.clip(pad_x + jitter_x, 0, target_w - img_w)

    # Place the image on the canvas using alpha blending
    for c in range(3):  # RGB channels
        alpha_mask = img_arr[:, :, 3] / 255.0
        canvas_region = canvas[
            start_y : start_y + img_h, start_x : start_x + img_w, c
        ]
        img_region = img_arr[:, :, c]

        canvas[start_y : start_y + img_h, start_x : start_x + img_w, c] = (
            img_region * alpha_mask + canvas_region * (1 - alpha_mask)
        ).astype(np.uint8)

    canvas[:, :, 3] = 255
    return canvas


# pylint: disable=broad-exception-caught
def generate_data(
    image_path, input_shape, negatives_paths=None, num_samples=500
):
    """Generate synthetic dataset from golden PNG image."""
    # Load the golden image
    img = Image.open(image_path).convert("RGBA")
    img_arr = np.array(img)

    # Pre-load negative images if provided
    neg_images = []
    if negatives_paths:
        for p in negatives_paths:
            try:
                n_img = Image.open(p).convert("RGBA")
                neg_images.append(np.array(n_img))
            except Exception as e:
                print(f"Warning: Failed to load negative {p}: {e}")

    raw_x = []
    raw_y = []

    for _ in range(num_samples // 2):
        # --- Positive Samples (The telltale is present) ---
        canvas = generate_background(input_shape)
        canvas = overlay_image(canvas, img_arr, input_shape)

        # Normalize to 0.0 - 1.0 (float32) as typical for TFLite inputs
        raw_x.append(canvas.astype(np.float32) / 255.0)
        raw_y.append(1.0)  # Label: Present

        # --- Negative Samples (The telltale is NOT present) ---
        canvas_neg = generate_background(input_shape)

        if neg_images and np.random.rand() > 0.5:
            # Use a distractor image (Other Telltale)
            distractor = neg_images[np.random.randint(len(neg_images))]
            canvas_neg = overlay_image(canvas_neg, distractor, input_shape)

        canvas_neg[:, :, 3] = 255  # Opaque

        raw_x.append(canvas_neg.astype(np.float32) / 255.0)
        raw_y.append(0.0)  # Label: Not Present

    # Convert to numpy arrays
    np_x = np.array(raw_x)
    np_y = np.array(raw_y)

    # Shuffle
    indices = np.arange(len(np_x))
    np.random.shuffle(indices)
    return np_x[indices], np_y[indices]


# pylint: enable=broad-exception-caught


def main():
    """Main Keras TFLite training routine."""
    parser = argparse.ArgumentParser(
        description="Train a simple TFLite model for telltale detection."
    )
    parser.add_argument(
        "--input",
        required=True,
        help="Path to the golden telltale image (PNG).",
    )
    parser.add_argument(
        "--output", required=True, help="Path to save the .tflite model."
    )
    parser.add_argument(
        "--margin",
        type=int,
        default=10,
        help="Margin around the image (matches safety monitor logic).",
    )
    parser.add_argument(
        "--negatives_dir",
        help="Directory containing other telltales as negative examples.",
    )

    args = parser.parse_args()

    if not os.path.exists(args.input):
        print(f"Error: Input file {args.input} not found.")
        return

    negatives_paths = []
    if args.negatives_dir:
        if os.path.exists(args.negatives_dir):
            all_pngs = glob.glob(os.path.join(args.negatives_dir, "*.png"))
            # Exclude self
            abs_input = os.path.abspath(args.input)
            for p in all_pngs:
                if os.path.abspath(p) != abs_input:
                    negatives_paths.append(p)
            print(f"Found {len(negatives_paths)} negative samples.")
        else:
            print(
                f"Warning: Negatives directory {args.negatives_dir} "
                f"not found."
            )

    # Determine dimensions
    img = Image.open(args.input)
    w, h = img.size

    # The safety monitor adds 2 * margin to width and height
    input_h = h + (args.margin * 2)
    input_w = w + (args.margin * 2)
    input_shape = (input_h, input_w, 4)  # 4 channels (RGBA)

    print(f"Image size: {w}x{h}")
    print(f"Model Input Shape: {input_shape}")

    # Generate Data
    print("Generating synthetic training data...")
    X_train, y_train = generate_data(
        args.input,
        input_shape,
        negatives_paths=negatives_paths,
        num_samples=500,
    )

    # Create and Train Model
    print("Training model...")
    model = create_model(input_shape)
    model.fit(X_train, y_train, epochs=30, verbose=1)

    # Convert to TFLite
    print("Converting to TFLite...")
    converter = tf.lite.TFLiteConverter.from_keras_model(model)
    tflite_model = converter.convert()

    # Save
    with open(args.output, "wb") as f:
        f.write(tflite_model)

    basename = os.path.basename(args.output)
    print(f"Success! Model saved to: {args.output}")
    print("\nTo use this model:")
    print(
        "1. Copy it to the device:"
        f" /data/vendor/com.google.sdv.display_safety.har/assets/common/"
        f"artifacts/display-1/{basename}"
    )
    print("2. Ensure safety monitor is running with 'tflite' feature enabled.")


if __name__ == "__main__":
    main()
