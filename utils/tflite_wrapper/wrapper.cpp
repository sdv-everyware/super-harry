/*
 * Copyright (C) 2025 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

#include "wrapper.hpp"

#include "tensorflow/lite/delegates/nnapi/nnapi_delegate.h"
#include "tensorflow/lite/interpreter.h"
#include "tensorflow/lite/kernels/register.h"
#include "tensorflow/lite/model.h"

#include <iostream>
#include <memory>
#include <vector>

struct HarTfliteWrapper {
  std::unique_ptr<tflite::FlatBufferModel> model;
  std::unique_ptr<tflite::Interpreter> interpreter;
  tflite::ops::builtin::BuiltinOpResolver resolver;
  std::unique_ptr<tflite::StatefulNnApiDelegate> nnapi_delegate;
};

extern "C" {

HarTfliteWrapper *HarTfliteWrapper_create() { return new HarTfliteWrapper(); }

void HarTfliteWrapper_delete(HarTfliteWrapper *wrapper) { delete wrapper; }

bool HarTfliteWrapper_LoadModel(HarTfliteWrapper *wrapper, const char *model_path,
                                HarTfliteDelegate delegate_type) {
  if (!wrapper)
    return false;
  wrapper->model = tflite::FlatBufferModel::BuildFromFile(model_path);
  if (!wrapper->model) {
    return false;
  }

  tflite::InterpreterBuilder builder(*wrapper->model, wrapper->resolver);
  if (builder(&wrapper->interpreter) != kTfLiteOk) {
    return false;
  }

  if (delegate_type == HAR_TFLITE_DELEGATE_NNAPI) {
    tflite::StatefulNnApiDelegate::Options options;
    wrapper->nnapi_delegate = std::make_unique<tflite::StatefulNnApiDelegate>(options);
    if (wrapper->interpreter->ModifyGraphWithDelegate(wrapper->nnapi_delegate.get()) != kTfLiteOk) {
      std::cerr << "Safety Monitor: Failed to apply NNAPI delegate, falling back to CPU."
                << std::endl;
    }
  } else if (delegate_type == HAR_TFLITE_DELEGATE_GPU) {
    std::cerr << "Safety Monitor: GPU delegate not supported in this build, falling back to CPU."
              << std::endl;
  }

  if (wrapper->interpreter->AllocateTensors() != kTfLiteOk) {
    return false;
  }

  return true;
}

bool HarTfliteWrapper_ResizeInput(HarTfliteWrapper *wrapper, int index, int width, int height,
                                  int channels) {
  if (!wrapper || !wrapper->interpreter)
    return false;
  std::vector<int> dims = {1, height, width, channels};
  if (wrapper->interpreter->ResizeInputTensor(index, dims) != kTfLiteOk) {
    return false;
  }
  if (wrapper->interpreter->AllocateTensors() != kTfLiteOk) {
    return false;
  }
  return true;
}

bool HarTfliteWrapper_CopyInput(HarTfliteWrapper *wrapper, int index, const uint8_t *data,
                                size_t size) {
  if (!wrapper || !wrapper->interpreter)
    return false;
  TfLiteTensor *input_tensor = wrapper->interpreter->input_tensor(index);
  if (!input_tensor)
    return false;

  if (input_tensor->bytes != size) {
    return false;
  }

  memcpy(input_tensor->data.raw, data, size);
  return true;
}

bool HarTfliteWrapper_Invoke(HarTfliteWrapper *wrapper) {
  if (!wrapper || !wrapper->interpreter)
    return false;
  return wrapper->interpreter->Invoke() == kTfLiteOk;
}

float HarTfliteWrapper_GetOutputValue(HarTfliteWrapper *wrapper, int index) {
  if (!wrapper || !wrapper->interpreter)
    return 0.0f;
  TfLiteTensor *output_tensor = wrapper->interpreter->output_tensor(index);
  if (!output_tensor)
    return 0.0f;

  if (output_tensor->type == kTfLiteFloat32) {
    return output_tensor->data.f[0];
  }
  return 0.0f;
}
}
