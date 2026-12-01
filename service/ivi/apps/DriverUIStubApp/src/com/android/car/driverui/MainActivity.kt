/*
 * Copyright (C) 2025 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.android.car.driverui

import android.os.Bundle
import android.view.Gravity
import android.widget.TextView
import androidx.activity.ComponentActivity
import android.util.Log

/**
 * Main activity for the DriverUI stub app.
 * This activity displays a simple text view with the app name.
 */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Log.i(TAG, "DriverUI MainActivity Ready!")

        val textView = TextView(this).apply {
            text = "DriverUIStubApp"
            textSize = 24f
            gravity = Gravity.CENTER
        }

        setContentView(textView)
    }

    companion object {
        const val TAG = "MainActivity-DriverUIStubApp"
    }
}
