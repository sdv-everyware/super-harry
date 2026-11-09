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

#pragma once
#include <stdint.h>
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef enum {
    HAR_TFLITE_DELEGATE_CPU = 0,
    HAR_TFLITE_DELEGATE_GPU = 1,
    HAR_TFLITE_DELEGATE_NNAPI = 2,
} HarTfliteDelegate;

typedef struct HarTfliteWrapper HarTfliteWrapper;

HarTfliteWrapper* HarTfliteWrapper_create();
void HarTfliteWrapper_delete(HarTfliteWrapper* wrapper);
bool HarTfliteWrapper_LoadModel(HarTfliteWrapper* wrapper, const char* model_path,
    HarTfliteDelegate delegate_type);
bool HarTfliteWrapper_ResizeInput(HarTfliteWrapper* wrapper, int index, int width, int height,
    int channels);
bool HarTfliteWrapper_CopyInput(HarTfliteWrapper* wrapper, int index, const uint8_t* data,
    size_t size);
bool HarTfliteWrapper_Invoke(HarTfliteWrapper* wrapper);
float HarTfliteWrapper_GetOutputValue(HarTfliteWrapper* wrapper, int index);

#ifdef __cplusplus
}
#endif
