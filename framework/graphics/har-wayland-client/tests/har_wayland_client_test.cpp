/*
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

// The client shim against the server shim: the master runs on a thread of its own, as in the
// panel's process, and the client on the test's thread with its input thread.

#include <gtest/gtest.h>
#include <stdlib.h>
#include <unistd.h>

#include <atomic>
#include <chrono>
#include <string>
#include <thread>

#include "har_wayland_client.h"
#include "har_wayland_server.h"

// The test's clients disconnect without destroying every proxy of libwayland's own: those
// leaks are the client library's. What the shims leak is still reported.
extern "C" const char* __lsan_default_suppressions() {
    return "leak:libwayland_client.so\n";
}

namespace {

constexpr char kSocket[] = "wayland-client-test";
constexpr uint32_t kXrgb8888 = 0x34325258u;

// A master that answers every frame request at once and releases every buffer it gets.
class Master {
  public:
    explicit Master(const std::string& runtime_dir) {
        setenv("XDG_RUNTIME_DIR", runtime_dir.c_str(), 1);
        server_ = hws_create(kSocket);
        if (server_ != nullptr) {
            thread_ = std::thread([this] { Run(); });
        }
    }

    ~Master() {
        stop_ = true;
        if (thread_.joinable()) {
            thread_.join();
        }
        hws_destroy(server_);
    }

    bool running() const { return server_ != nullptr; }

  private:
    void Run() {
        while (!stop_) {
            hws_dispatch(server_, 5);
            hws_event ev;
            while (hws_next_event(server_, &ev) == 1) {
                if (ev.acquire_fence_fd >= 0) {
                    close(ev.acquire_fence_fd);
                }
                if (ev.type != HWS_EVENT_ZONE_COMMIT) {
                    continue;
                }
                if (ev.buffer != nullptr) {
                    hws_buffer_release(ev.buffer, -1);
                }
                if (ev.frame_requested != 0) {
                    hws_zone_frame_done(ev.zone, 0);
                }
            }
            hws_flush(server_);
        }
    }

    hws_server* server_ = nullptr;
    std::thread thread_;
    std::atomic<bool> stop_{false};
};

class ClientTest : public ::testing::Test {
  protected:
    void SetUp() override {
        std::string dir = ::testing::TempDir() + "har-wayland-client-XXXXXX";
        ASSERT_NE(mkdtemp(dir.data()), nullptr);
        runtime_dir_ = dir;
    }

    void TearDown() override {
        unlink((runtime_dir_ + "/" + kSocket).c_str());
        unlink((runtime_dir_ + "/" + kSocket + ".lock").c_str());
        rmdir(runtime_dir_.c_str());
    }

    std::string runtime_dir_;
};

TEST_F(ClientTest, WhatTheInputThreadReadIsDispatchedWithoutAWait) {
    Master master(runtime_dir_);
    ASSERT_TRUE(master.running());
    hwc_connection* conn = hwc_connect(kSocket);
    ASSERT_NE(conn, nullptr);
    ASSERT_EQ(hwc_input_start(conn, [](void*, uint32_t, int32_t, double, double) {}, nullptr), 0);
    hwc_zone* zone = hwc_zone_create(conn, "#zone/a", 4, 4);
    ASSERT_NE(zone, nullptr);
    hwc_buffer* buffer = hwc_shm_buffer_create(conn, 4, 4, kXrgb8888, 16);
    ASSERT_NE(buffer, nullptr);
    ASSERT_EQ(hwc_zone_present(zone, buffer, -1), 0);

    // The master answers at once. The input thread reads the socket for both queues, so the
    // frame.done is read by it and waits in this thread's queue.
    std::this_thread::sleep_for(std::chrono::milliseconds(200));
    auto start = std::chrono::steady_clock::now();
    int rc = hwc_dispatch_timeout(conn, 1000);
    auto waited = std::chrono::steady_clock::now() - start;
    EXPECT_EQ(rc, 0);
    EXPECT_EQ(hwc_zone_frame_pending(zone), 0);
    EXPECT_EQ(hwc_buffer_is_busy(buffer), 0);
    EXPECT_LT(waited, std::chrono::milliseconds(200)) << "waited for a message that was read";

    hwc_buffer_destroy(buffer);
    hwc_zone_destroy(zone);
    hwc_disconnect(conn);
}

}  // namespace
