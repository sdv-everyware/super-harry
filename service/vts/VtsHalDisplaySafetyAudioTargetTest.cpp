/*
 * Copyright (C) 2026 The Android Open Source Project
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

#include <android/binder_manager.h>
#include <android/binder_process.h>
#include <gtest/gtest.h>
#include <aidl/Gtest.h>
#include <aidl/Vintf.h>
#include <aidl/com/google/displaysafety/audio/IHarAudioVendor.h>
#include <aidl/com/google/displaysafety/audio/AudioUsage.h>
#include <aidl/com/google/displaysafety/audio/PcmFormat.h>
#include <aidl/com/google/displaysafety/audio/PlaybackMode.h>

#include <chrono>
#include <thread>
#include <vector>
#include <string>

using aidl::com::google::displaysafety::audio::IHarAudioVendor;
using aidl::com::google::displaysafety::audio::AudioUsage;
using aidl::com::google::displaysafety::audio::PcmFormat;
using aidl::com::google::displaysafety::audio::PlaybackMode;

class DisplaySafetyAudioHalTest : public testing::TestWithParam<std::string> {
  public:
    virtual void SetUp() override {
        const std::string instance = GetParam();
        ASSERT_TRUE(AServiceManager_isDeclared(instance.c_str()))
                << "Instance " << instance << " is not declared in VINTF manifest";
        ndk::SpAIBinder binder(AServiceManager_waitForService(instance.c_str()));
        service = IHarAudioVendor::fromBinder(binder);
        ASSERT_NE(service, nullptr) << "Failed to acquire binder for service instance: " << instance;
    }

    virtual void TearDown() override {
        // Ensure devices are closed
        if (service != nullptr) {
            std::vector<AudioUsage> usages = {
                AudioUsage::MEDIA_PLAYBACK,
                AudioUsage::SYSTEM_SOUND,
                AudioUsage::SAFETY_CHIME,
                AudioUsage::NAVIGATION_GUIDANCE,
                AudioUsage::VOICE_ASSISTANT
            };
            for (auto usage : usages) {
                service->closeDevice(usage);
            }
        }
    }

    std::shared_ptr<IHarAudioVendor> service;
};

// 1. Service Registration and Discovery
TEST_P(DisplaySafetyAudioHalTest, ServiceDeclaredAndBound) {
    ASSERT_NE(service, nullptr);
}

// 2. Playback Mode and Capabilities Queries
TEST_P(DisplaySafetyAudioHalTest, QueryPlaybackModeAndCapabilities) {
    PlaybackMode mode = PlaybackMode::UNKNOWN;
    ndk::ScopedAStatus status = service->getPlaybackMode(&mode);
    EXPECT_TRUE(status.isOk()) << status.getMessage();
    EXPECT_NE(mode, PlaybackMode::UNKNOWN);

    std::vector<AudioUsage> usages = {
        AudioUsage::MEDIA_PLAYBACK,
        AudioUsage::SYSTEM_SOUND,
        AudioUsage::SAFETY_CHIME,
        AudioUsage::NAVIGATION_GUIDANCE,
        AudioUsage::VOICE_ASSISTANT
    };

    for (auto usage : usages) {
        bool hasVol = false;
        status = service->hasVolumeControl(usage, &hasVol);
        EXPECT_TRUE(status.isOk());

        bool hasSpatial = false;
        status = service->hasSpatializationControl(usage, &hasSpatial);
        EXPECT_TRUE(status.isOk());
    }
}

// 3. Unopened Device Operations (Illegal State Rejection)
TEST_P(DisplaySafetyAudioHalTest, OperationsOnUnopenedDeviceReturnError) {
    AudioUsage usage = AudioUsage::SAFETY_CHIME;
    // Make sure device is closed first
    service->closeDevice(usage);

    double rate = 0.0;
    ndk::ScopedAStatus status = service->getPlaybackRate(usage, &rate);
    EXPECT_FALSE(status.isOk()) << "getPlaybackRate on unopened device should return an error";
    EXPECT_EQ(status.getExceptionCode(), EX_ILLEGAL_STATE);

    int bufferSize = 0;
    status = service->getBufferSizeBytes(usage, &bufferSize);
    EXPECT_FALSE(status.isOk()) << "getBufferSizeBytes on unopened device should return an error";
    EXPECT_EQ(status.getExceptionCode(), EX_ILLEGAL_STATE);

    PcmFormat format = PcmFormat::UNKNOWN;
    status = service->getPcmFormat(usage, &format);
    EXPECT_FALSE(status.isOk()) << "getPcmFormat on unopened device should return an error";
    EXPECT_EQ(status.getExceptionCode(), EX_ILLEGAL_STATE);

    std::vector<uint8_t> dummyData(256, 0);
    int queuedBytes = 0;
    status = service->queuePlayBytes(usage, dummyData, &queuedBytes);
    EXPECT_FALSE(status.isOk()) << "queuePlayBytes on unopened device should return an error";
    EXPECT_EQ(status.getExceptionCode(), EX_ILLEGAL_STATE);

    int pendingBytes = 0;
    status = service->getBytesPendingPlayback(usage, &pendingBytes);
    EXPECT_FALSE(status.isOk()) << "getBytesPendingPlayback on unopened device should return an error";
    EXPECT_EQ(status.getExceptionCode(), EX_ILLEGAL_STATE);

    int64_t flushToken = 0;
    status = service->flushRemainingBytes(usage, 1000000, &flushToken);
    EXPECT_FALSE(status.isOk()) << "flushRemainingBytes on unopened device should return an error";
    EXPECT_EQ(status.getExceptionCode(), EX_ILLEGAL_STATE);
}

// 4. Device Open and Close Lifecycle
TEST_P(DisplaySafetyAudioHalTest, OpenAndCloseDeviceLifecycle) {
    AudioUsage usage = AudioUsage::SAFETY_CHIME;

    // Open device
    ndk::ScopedAStatus status = service->openDevice(usage);
    ASSERT_TRUE(status.isOk()) << "openDevice failed: " << status.getMessage();

    // Verify properties while opened
    PcmFormat format = PcmFormat::UNKNOWN;
    status = service->getPcmFormat(usage, &format);
    EXPECT_TRUE(status.isOk());
    EXPECT_NE(format, PcmFormat::UNKNOWN);

    double rate = 0.0;
    status = service->getPlaybackRate(usage, &rate);
    EXPECT_TRUE(status.isOk());
    EXPECT_GT(rate, 0.0);

    int bufferSize = 0;
    status = service->getBufferSizeBytes(usage, &bufferSize);
    EXPECT_TRUE(status.isOk());
    EXPECT_GT(bufferSize, 0);

    // Close device
    status = service->closeDevice(usage);
    EXPECT_TRUE(status.isOk());

    // Operations after close should fail
    status = service->getPlaybackRate(usage, &rate);
    EXPECT_FALSE(status.isOk());
}

// 5. Volume Attenuation and Spatialization Control Verification
TEST_P(DisplaySafetyAudioHalTest, VolumeAndSpatializationControls) {
    AudioUsage usage = AudioUsage::SYSTEM_SOUND;
    ASSERT_TRUE(service->openDevice(usage).isOk());

    bool hasVol = false;
    ASSERT_TRUE(service->hasVolumeControl(usage, &hasVol).isOk());

    if (hasVol) {
        int initialVol = 0;
        ndk::ScopedAStatus status = service->getVolumeMillibel(usage, &initialVol);
        EXPECT_TRUE(status.isOk());

        // Set attenuation to -1000 mB (-10 dB)
        status = service->setVolumeMillibel(usage, -1000);
        EXPECT_TRUE(status.isOk());

        int currentVol = 0;
        status = service->getVolumeMillibel(usage, &currentVol);
        EXPECT_TRUE(status.isOk());
        EXPECT_EQ(currentVol, -1000);

        // Restore volume
        EXPECT_TRUE(service->setVolumeMillibel(usage, initialVol).isOk());
    }

    bool hasSpatial = false;
    ASSERT_TRUE(service->hasSpatializationControl(usage, &hasSpatial).isOk());

    if (hasSpatial) {
        EXPECT_TRUE(service->setSpatialization(usage, 1).isOk());
        EXPECT_TRUE(service->setSpatialization(usage, 0).isOk());
    }

    EXPECT_TRUE(service->closeDevice(usage).isOk());
}

// 6. Vendor Specific Custom Parameter Exchange
TEST_P(DisplaySafetyAudioHalTest, CustomParametersExchange) {
    AudioUsage usage = AudioUsage::SAFETY_CHIME;
    ASSERT_TRUE(service->openDevice(usage).isOk());

    std::string paramKey = "test_vendor_parameter_key";
    std::vector<uint8_t> payload = {0x01, 0x02, 0x03, 0x04, 0xAA, 0xBB};

    ndk::ScopedAStatus status = service->setCustomParameter(usage, paramKey, payload);
    EXPECT_TRUE(status.isOk()) << "setCustomParameter failed: " << status.getMessage();

    std::vector<uint8_t> returnedPayload;
    status = service->getCustomParameter(usage, paramKey, &returnedPayload);
    EXPECT_TRUE(status.isOk()) << "getCustomParameter failed: " << status.getMessage();

    EXPECT_TRUE(service->closeDevice(usage).isOk());
}

// 7. Audio Stream Queueing, Buffer Status and Flush Lifecycle
TEST_P(DisplaySafetyAudioHalTest, AudioStreamingAndFlushLifecycle) {
    AudioUsage usage = AudioUsage::SAFETY_CHIME;
    ASSERT_TRUE(service->openDevice(usage).isOk());

    int bufferSize = 0;
    ASSERT_TRUE(service->getBufferSizeBytes(usage, &bufferSize).isOk());
    ASSERT_GT(bufferSize, 0);

    std::vector<uint8_t> pcmBuffer(bufferSize, 0);
    int queuedBytes = 0;
    ndk::ScopedAStatus status = service->queuePlayBytes(usage, pcmBuffer, &queuedBytes);
    EXPECT_TRUE(status.isOk());
    EXPECT_GE(queuedBytes, 0);

    int pendingBytes = -1;
    status = service->getBytesPendingPlayback(usage, &pendingBytes);
    EXPECT_TRUE(status.isOk());
    EXPECT_GE(pendingBytes, 0);

    // Test non-blocking readiness query
    bool isReady = false;
    status = service->isReadyForMoreBytes(usage, 10000000, &isReady); // 10ms timeout
    EXPECT_TRUE(status.isOk());

    // Flush remaining bytes
    int64_t flushToken = 0;
    status = service->flushRemainingBytes(usage, 1000000000, &flushToken); // 1s timeout
    EXPECT_TRUE(status.isOk());

    bool flushDone = false;
    status = service->hasFlushCompleted(usage, flushToken, &flushDone);
    EXPECT_TRUE(status.isOk());

    // Stop flush test
    status = service->stopFlush(usage);
    EXPECT_TRUE(status.isOk());

    EXPECT_TRUE(service->closeDevice(usage).isOk());
}

// 8. Concurrent Audio Usages
TEST_P(DisplaySafetyAudioHalTest, ConcurrentAudioUsages) {
    AudioUsage usageChime = AudioUsage::SAFETY_CHIME;
    AudioUsage usageSystem = AudioUsage::SYSTEM_SOUND;

    ASSERT_TRUE(service->openDevice(usageChime).isOk());
    ASSERT_TRUE(service->openDevice(usageSystem).isOk());

    std::vector<uint8_t> chunk(512, 0x11);
    int queued1 = 0, queued2 = 0;

    EXPECT_TRUE(service->queuePlayBytes(usageChime, chunk, &queued1).isOk());
    EXPECT_TRUE(service->queuePlayBytes(usageSystem, chunk, &queued2).isOk());

    EXPECT_TRUE(service->closeDevice(usageChime).isOk());
    EXPECT_TRUE(service->closeDevice(usageSystem).isOk());
}

// 9. Stress Testing Rapid Open/Close Lifecycle
TEST_P(DisplaySafetyAudioHalTest, RapidOpenCloseLifecycleStress) {
    AudioUsage usage = AudioUsage::SAFETY_CHIME;
    constexpr int kStressIterations = 50;

    for (int i = 0; i < kStressIterations; ++i) {
        ASSERT_TRUE(service->openDevice(usage).isOk()) << "Failed open on iteration " << i;
        ASSERT_TRUE(service->closeDevice(usage).isOk()) << "Failed close on iteration " << i;
    }
}

// 10. Performance: Startup Latency to Open Device
TEST_P(DisplaySafetyAudioHalTest, PerformanceOpenDeviceLatency) {
    AudioUsage usage = AudioUsage::SAFETY_CHIME;

    auto startTime = std::chrono::high_resolution_clock::now();
    ndk::ScopedAStatus status = service->openDevice(usage);
    auto endTime = std::chrono::high_resolution_clock::now();

    ASSERT_TRUE(status.isOk());

    auto durationMs = std::chrono::duration_cast<std::chrono::milliseconds>(endTime - startTime).count();
    // Safety requirement: openDevice latency should be under 100ms
    EXPECT_LT(durationMs, 100) << "openDevice latency exceeded threshold: " << durationMs << " ms";

    EXPECT_TRUE(service->closeDevice(usage).isOk());
}

GTEST_ALLOW_UNINSTANTIATED_PARAMETERIZED_TEST(DisplaySafetyAudioHalTest);
INSTANTIATE_TEST_SUITE_P(
        PerInstance, DisplaySafetyAudioHalTest,
        testing::ValuesIn(android::getAidlHalInstanceNames(IHarAudioVendor::descriptor)),
        android::PrintInstanceNameToString);

int main(int argc, char** argv) {
    ::testing::InitGoogleTest(&argc, argv);
    ABinderProcess_startThreadPool();
    return RUN_ALL_TESTS();
}
