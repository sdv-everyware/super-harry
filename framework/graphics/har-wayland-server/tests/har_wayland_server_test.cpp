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

// The server shim with real clients: an in-process wl_display on a socket in a temporary
// runtime directory, and libwayland-client connections to it, all on the test's thread. A
// request reaches the server in Exchange(), an answer the client in the same call.

#include <gtest/gtest.h>
#include <poll.h>
#include <stdlib.h>
#include <sys/stat.h>
#include <unistd.h>
#include <wayland-client.h>

#include <chrono>
#include <thread>

#include <memory>
#include <string>
#include <vector>

#include "har-zone-client-protocol.h"
#include "har_wayland_server.h"
#include "linux-dmabuf-unstable-v1-client-protocol.h"
#include "linux-explicit-synchronization-unstable-v1-client-protocol.h"
#include "xdg-shell-client-protocol.h"

// The test's clients disconnect without destroying their proxies (libwayland leaves that to the
// application): those leaks are the client library's. What the server leaks is still reported.
extern "C" const char* __lsan_default_suppressions() {
    return "leak:libwayland_client.so\n";
}

#ifdef HWS_TEST_BUFFER_REUSE
// ASan holds freed memory back (its quarantine), so that a new buffer never gets the address of
// a destroyed one. har_wayland_server_reuse_tests is built without it.
extern "C" const char* __asan_default_options() {
    return "quarantine_size_mb=0";
}
#endif

namespace {

constexpr char kDefaultTag[] = "#zone/default";

// A connection with the globals the tests use.
struct Client {
    wl_display* display = nullptr;
    wl_registry* registry = nullptr;
    wl_compositor* compositor = nullptr;
    wl_shm* shm = nullptr;
    wl_seat* seat = nullptr;
    xdg_wm_base* wm_base = nullptr;
    har_zone_manager* zones = nullptr;
    zwp_linux_dmabuf_v1* dmabuf = nullptr;
    zwp_linux_explicit_synchronization_v1* sync = nullptr;

    ~Client() {
        if (display != nullptr) {
            wl_display_disconnect(display);
        }
    }

    // The protocol error the server posted, or 0.
    uint32_t ProtocolError(const wl_interface** interface = nullptr) const {
        const wl_interface* where = nullptr;
        uint32_t id = 0;
        if (wl_display_get_error(display) != EPROTO) {
            return 0;
        }
        uint32_t code = wl_display_get_protocol_error(display, &where, &id);
        if (interface != nullptr) {
            *interface = where;
        }
        return code;
    }
};

void RegistryGlobal(void* data, wl_registry* registry, uint32_t name, const char* interface,
                    uint32_t version) {
    auto* c = static_cast<Client*>(data);
    std::string iface(interface);
    if (iface == wl_compositor_interface.name) {
        c->compositor = static_cast<wl_compositor*>(
                wl_registry_bind(registry, name, &wl_compositor_interface, 4));
    } else if (iface == wl_shm_interface.name) {
        c->shm = static_cast<wl_shm*>(wl_registry_bind(registry, name, &wl_shm_interface, 1));
    } else if (iface == wl_seat_interface.name) {
        c->seat = static_cast<wl_seat*>(
                wl_registry_bind(registry, name, &wl_seat_interface, version < 5 ? version : 5));
    } else if (iface == xdg_wm_base_interface.name) {
        c->wm_base = static_cast<xdg_wm_base*>(
                wl_registry_bind(registry, name, &xdg_wm_base_interface, 3));
    } else if (iface == har_zone_manager_interface.name) {
        c->zones = static_cast<har_zone_manager*>(
                wl_registry_bind(registry, name, &har_zone_manager_interface, 1));
    } else if (iface == zwp_linux_dmabuf_v1_interface.name) {
        c->dmabuf = static_cast<zwp_linux_dmabuf_v1*>(
                wl_registry_bind(registry, name, &zwp_linux_dmabuf_v1_interface, 3));
    } else if (iface == zwp_linux_explicit_synchronization_v1_interface.name) {
        c->sync = static_cast<zwp_linux_explicit_synchronization_v1*>(wl_registry_bind(
                registry, name, &zwp_linux_explicit_synchronization_v1_interface, 2));
    }
}

void RegistryGlobalRemove(void*, wl_registry*, uint32_t) {}

const wl_registry_listener kRegistryListener = {RegistryGlobal, RegistryGlobalRemove};

// An xdg window: a surface with an xdg_surface and an xdg_toplevel.
struct Window {
    wl_surface* surface = nullptr;
    xdg_surface* xdg = nullptr;
    xdg_toplevel* toplevel = nullptr;
};

// A wl_shm buffer that counts the releases the server sends for it.
struct ShmBuffer {
    wl_buffer* buffer = nullptr;
    int releases = 0;
};

void BufferRelease(void* data, wl_buffer*) {
    static_cast<ShmBuffer*>(data)->releases++;
}

const wl_buffer_listener kBufferListener = {BufferRelease};

// Creates `out` as an XRGB8888 wl_shm buffer of `width` x `height`.
void MakeShmBuffer(Client* c, int32_t width, int32_t height, ShmBuffer* out) {
    int32_t stride = width * 4;
    // An unlinked file: the host's C library may predate memfd_create.
    std::string path = ::testing::TempDir() + "har-wayland-shm-XXXXXX";
    int fd = mkstemp(path.data());
    ASSERT_GE(fd, 0);
    unlink(path.c_str());
    ASSERT_EQ(ftruncate(fd, stride * height), 0);
    wl_shm_pool* pool = wl_shm_create_pool(c->shm, fd, stride * height);
    out->buffer =
            wl_shm_pool_create_buffer(pool, 0, width, height, stride, WL_SHM_FORMAT_XRGB8888);
    wl_buffer_add_listener(out->buffer, &kBufferListener, out);
    wl_shm_pool_destroy(pool);
    close(fd);
}

// Asks for a frame callback on `surface`; `*done` counts its done events.
wl_callback* RequestFrame(wl_surface* surface, int* done) {
    static const wl_callback_listener listener = {
            [](void* data, wl_callback*, uint32_t) { (*static_cast<int*>(data))++; }};
    wl_callback* callback = wl_surface_frame(surface);
    wl_callback_add_listener(callback, &listener, done);
    return callback;
}

// An unlinked file of `size` bytes, as the fd of a dmabuf or a fence in a request.
int TempFile(off_t size) {
    std::string path = ::testing::TempDir() + "har-wayland-file-XXXXXX";
    int fd = mkstemp(path.data());
    if (fd >= 0) {
        unlink(path.c_str());
        if (ftruncate(fd, size) != 0) {
            close(fd);
            return -1;
        }
    }
    return fd;
}

// A surface of `client` bound to the zone `tag` with har_zone.
wl_surface* ZoneSurface(Client* client, const char* tag) {
    wl_surface* surface = wl_compositor_create_surface(client->compositor);
    har_zone_manager_bind(client->zones, surface, tag);
    return surface;
}

// What a client's wl_touch received, one string an event ("down 0", "up 0", "cancel").
struct TouchLog {
    wl_touch* touch = nullptr;
    std::vector<std::string> events;
};

const wl_touch_listener kTouchListener = {
        [](void* data, wl_touch*, uint32_t, uint32_t, wl_surface*, int32_t id, wl_fixed_t,
           wl_fixed_t) {
            static_cast<TouchLog*>(data)->events.push_back("down " + std::to_string(id));
        },
        [](void* data, wl_touch*, uint32_t, uint32_t, int32_t id) {
            static_cast<TouchLog*>(data)->events.push_back("up " + std::to_string(id));
        },
        [](void* data, wl_touch*, uint32_t, int32_t id, wl_fixed_t, wl_fixed_t) {
            static_cast<TouchLog*>(data)->events.push_back("motion " + std::to_string(id));
        },
        [](void*, wl_touch*) {},
        [](void* data, wl_touch*) { static_cast<TouchLog*>(data)->events.push_back("cancel"); },
        [](void*, wl_touch*, int32_t, wl_fixed_t, wl_fixed_t) {},
        [](void*, wl_touch*, int32_t, wl_fixed_t) {},
};

// Asks `client`'s seat for wl_touch and logs what it receives into `log`.
void ListenForTouch(Client* client, TouchLog* log) {
    log->touch = wl_seat_get_touch(client->seat);
    wl_touch_add_listener(log->touch, &kTouchListener, log);
}

class ServerTest : public ::testing::Test {
  protected:
    void SetUp() override {
        std::string dir = ::testing::TempDir() + "har-wayland-XXXXXX";
        ASSERT_NE(mkdtemp(dir.data()), nullptr);
        runtime_dir_ = dir;
        setenv("XDG_RUNTIME_DIR", runtime_dir_.c_str(), 1);
        server_ = hws_create("wayland-test");
        ASSERT_NE(server_, nullptr);
        ASSERT_EQ(hws_set_default_xdg_tag(server_, kDefaultTag), 0);
    }

    void TearDown() override {
        clients_.clear();
        if (server_ != nullptr) {
            Exchange();
            hws_destroy(server_);
        }
        unlink((runtime_dir_ + "/wayland-test").c_str());
        unlink((runtime_dir_ + "/wayland-test.lock").c_str());
        rmdir(runtime_dir_.c_str());
    }

    // A new client with its globals bound.
    Client* Connect() {
        auto client = std::make_unique<Client>();
        client->display = wl_display_connect("wayland-test");
        if (client->display == nullptr) {
            ADD_FAILURE() << "cannot connect";
            return nullptr;
        }
        client->registry = wl_display_get_registry(client->display);
        wl_registry_add_listener(client->registry, &kRegistryListener, client.get());
        clients_.push_back(std::move(client));
        Client* c = clients_.back().get();
        EXPECT_TRUE(Roundtrip(c));
        return c;
    }

    // Closes the connection, as a client that exits does.
    void Disconnect(Client* client) {
        for (auto it = clients_.begin(); it != clients_.end(); ++it) {
            if (it->get() == client) {
                clients_.erase(it);
                break;
            }
        }
        Exchange();
    }

    // Lets the server read what the clients sent and the clients read what it answered.
    void Exchange() {
        for (int round = 0; round < 3; round++) {
            for (auto& c : clients_) {
                wl_display_flush(c->display);
            }
            ASSERT_EQ(hws_dispatch(server_, 0), 0);
            DrainEvents();
            for (auto& c : clients_) {
                ReadEvents(c.get());
            }
        }
    }

    // Exchanges until the server answered a sync of `client`. False when the client got an
    // error instead.
    bool Roundtrip(Client* client) {
        bool done = false;
        wl_callback* callback = wl_display_sync(client->display);
        static const wl_callback_listener listener = {
                [](void* data, wl_callback*, uint32_t) { *static_cast<bool*>(data) = true; }};
        wl_callback_add_listener(callback, &listener, &done);
        for (int i = 0; i < 50 && !done && wl_display_get_error(client->display) == 0; i++) {
            Exchange();
        }
        wl_callback_destroy(callback);
        return done;
    }

    // The events the shim queued since the last call.
    std::vector<hws_event> TakeEvents() {
        DrainEvents();
        return std::move(events_);
    }

    // How many of `events` are of `type`.
    // The zones of the ZONE_BOUND events in `events`, in order.
    static std::vector<hws_zone*> BoundZones(const std::vector<hws_event>& events) {
        std::vector<hws_zone*> zones;
        for (const hws_event& e : events) {
            if (e.type == HWS_EVENT_ZONE_BOUND) {
                zones.push_back(e.zone);
            }
        }
        return zones;
    }

    // The zone of the ZONE_BOUND event of `tag` in `events`, or null.
    static hws_zone* BoundZone(const std::vector<hws_event>& events, const char* tag) {
        for (const hws_event& e : events) {
            if (e.type == HWS_EVENT_ZONE_BOUND && std::string(e.tag) == tag) {
                return e.zone;
            }
        }
        return nullptr;
    }

    static size_t Count(const std::vector<hws_event>& events, uint32_t type) {
        size_t n = 0;
        for (const hws_event& e : events) {
            n += e.type == type ? 1 : 0;
        }
        return n;
    }

    // A window of `client` that got a zone at its first commit.
    Window MapWindow(Client* client, const char* app_id) {
        Window w;
        w.surface = wl_compositor_create_surface(client->compositor);
        w.xdg = xdg_wm_base_get_xdg_surface(client->wm_base, w.surface);
        w.toplevel = xdg_surface_get_toplevel(w.xdg);
        xdg_toplevel_set_app_id(w.toplevel, app_id);
        wl_surface_commit(w.surface);
        EXPECT_TRUE(Roundtrip(client));
        return w;
    }

    hws_server* server_ = nullptr;
    std::vector<std::unique_ptr<Client>> clients_;

  private:
    void DrainEvents() {
        hws_event ev;
        while (hws_next_event(server_, &ev) == 1) {
            // Closed, but the number stays in the event: a test may check that there was one.
            if (ev.acquire_fence_fd >= 0) {
                close(ev.acquire_fence_fd);
            }
            events_.push_back(ev);
        }
    }

    static void ReadEvents(Client* c) {
        wl_display* d = c->display;
        while (wl_display_prepare_read(d) != 0) {
            if (wl_display_dispatch_pending(d) < 0) {
                return;
            }
        }
        pollfd p = {wl_display_get_fd(d), POLLIN, 0};
        if (poll(&p, 1, 0) > 0 && (p.revents & POLLIN)) {
            wl_display_read_events(d);
        } else {
            wl_display_cancel_read(d);
        }
        wl_display_dispatch_pending(d);
    }

    std::string runtime_dir_;
    std::vector<hws_event> events_;
};

// ---- commits ---------------------------------------------------------------------------------

TEST_F(ServerTest, ACommitWithoutAttachIsNoNewFrame) {
    Client* c = Connect();
    wl_surface* surface = ZoneSurface(c, "#zone/a");
    ShmBuffer b;
    MakeShmBuffer(c, 4, 4, &b);
    wl_surface_attach(surface, b.buffer, 0, 0);
    wl_surface_commit(surface);
    ASSERT_TRUE(Roundtrip(c));
    std::vector<hws_event> events = TakeEvents();
    ASSERT_EQ(Count(events, HWS_EVENT_ZONE_COMMIT), 1u);
    EXPECT_NE(events.back().buffer, nullptr);

    // Only a frame request, as a toolkit sends while it waits for the next frame.
    wl_callback* frame = wl_surface_frame(surface);
    wl_surface_commit(surface);
    ASSERT_TRUE(Roundtrip(c));
    events = TakeEvents();
    ASSERT_EQ(events.size(), 1u);
    EXPECT_EQ(events[0].type, HWS_EVENT_ZONE_COMMIT);
    EXPECT_EQ(events[0].buffer, nullptr) << "the buffer on screen reported as a new frame";
    EXPECT_EQ(events[0].frame_requested, 1u);
    EXPECT_EQ(b.releases, 0);

    // Without a frame request the commit is not reported at all.
    wl_surface_commit(surface);
    ASSERT_TRUE(Roundtrip(c));
    EXPECT_TRUE(TakeEvents().empty());
    wl_callback_destroy(frame);
}

TEST_F(ServerTest, EveryBufferHasASerialOfItsOwn) {
    Client* c = Connect();
    wl_surface* surface = ZoneSurface(c, "#zone/a");
    std::vector<uint64_t> serials;
    for (int i = 0; i < 3; i++) {
        // One buffer at a time: the next one may get the address of the destroyed one.
        ShmBuffer b;
        MakeShmBuffer(c, 4, 4, &b);
        wl_surface_attach(surface, b.buffer, 0, 0);
        wl_surface_commit(surface);
        ASSERT_TRUE(Roundtrip(c));
        wl_buffer_destroy(b.buffer);
        ASSERT_TRUE(Roundtrip(c));
        std::vector<hws_event> events = TakeEvents();
        ASSERT_EQ(Count(events, HWS_EVENT_ZONE_COMMIT), 1u);
        ASSERT_EQ(Count(events, HWS_EVENT_BUFFER_DESTROYED), 1u);
        uint64_t committed = 0;
        for (const hws_event& e : events) {
            if (e.type == HWS_EVENT_ZONE_COMMIT) {
                committed = e.buffer_serial;
            } else if (e.type == HWS_EVENT_BUFFER_DESTROYED) {
                EXPECT_EQ(e.buffer_serial, committed) << "destroyed under another serial";
            }
        }
        EXPECT_NE(committed, 0u);
        serials.push_back(committed);
    }
    EXPECT_LT(serials[0], serials[1]);
    EXPECT_LT(serials[1], serials[2]);
}

TEST_F(ServerTest, ABufferAtTheAddressOfADestroyedOneHasAnotherSerial) {
#ifndef HWS_TEST_BUFFER_REUSE
    GTEST_SKIP() << "an address comes back only without ASan's quarantine: see "
                    "har_wayland_server_reuse_tests";
#endif
    Client* c = Connect();
    wl_surface* surface = ZoneSurface(c, "#zone/a");
    std::vector<std::pair<hws_buffer*, uint64_t>> seen;
    for (int i = 0; i < 20; i++) {
        ShmBuffer b;
        MakeShmBuffer(c, 4, 4, &b);
        wl_surface_attach(surface, b.buffer, 0, 0);
        wl_surface_commit(surface);
        ASSERT_TRUE(Roundtrip(c));
        hws_buffer* address = nullptr;
        uint64_t serial = 0;
        for (const hws_event& e : TakeEvents()) {
            if (e.type == HWS_EVENT_ZONE_COMMIT) {
                address = e.buffer;
                serial = e.buffer_serial;
            }
        }
        ASSERT_NE(address, nullptr);
        for (const auto& [old_address, old_serial] : seen) {
            if (old_address == address) {
                EXPECT_NE(old_serial, serial) << "a buffer at the address of a destroyed one";
                return;
            }
        }
        seen.emplace_back(address, serial);
        // Destroyed and drained: the shim frees the buffer.
        wl_buffer_destroy(b.buffer);
        ASSERT_TRUE(Roundtrip(c));
        TakeEvents();
    }
    FAIL() << "no buffer got the address of a destroyed one in 20 tries";
}

TEST_F(ServerTest, TheBufferInfoCarriesTheSerial) {
    Client* c = Connect();
    wl_surface* surface = ZoneSurface(c, "#zone/a");
    ShmBuffer b;
    MakeShmBuffer(c, 4, 4, &b);
    wl_surface_attach(surface, b.buffer, 0, 0);
    wl_surface_commit(surface);
    ASSERT_TRUE(Roundtrip(c));
    std::vector<hws_event> events = TakeEvents();
    ASSERT_EQ(Count(events, HWS_EVENT_ZONE_COMMIT), 1u);
    const hws_event& commit = events.back();
    hws_buffer_info info;
    hws_buffer_get_info(commit.buffer, &info);
    EXPECT_EQ(info.serial, commit.buffer_serial);
}

// ---- buffers and explicit sync ---------------------------------------------------------------

struct ReleaseLog {
    int immediate = 0;
    int fenced = 0;
};

const zwp_linux_buffer_release_v1_listener kReleaseListener = {
        [](void* data, zwp_linux_buffer_release_v1*, int32_t fence) {
            static_cast<ReleaseLog*>(data)->fenced++;
            close(fence);
        },
        [](void* data, zwp_linux_buffer_release_v1*) {
            static_cast<ReleaseLog*>(data)->immediate++;
        },
};

TEST_F(ServerTest, AReleaseObjectDoesNotReplaceWlBufferRelease) {
    Client* c = Connect();
    ASSERT_NE(c->sync, nullptr);
    wl_surface* surface = ZoneSurface(c, "#zone/a");
    zwp_linux_surface_synchronization_v1* sync =
            zwp_linux_explicit_synchronization_v1_get_synchronization(c->sync, surface);
    ShmBuffer b;
    MakeShmBuffer(c, 4, 4, &b);
    ReleaseLog log;
    zwp_linux_buffer_release_v1* release =
            zwp_linux_surface_synchronization_v1_get_release(sync);
    zwp_linux_buffer_release_v1_add_listener(release, &kReleaseListener, &log);
    wl_surface_attach(surface, b.buffer, 0, 0);
    wl_surface_commit(surface);
    ASSERT_TRUE(Roundtrip(c));
    std::vector<hws_event> events = TakeEvents();
    ASSERT_EQ(Count(events, HWS_EVENT_ZONE_COMMIT), 1u);
    hws_buffer_release(events.back().buffer, -1);
    ASSERT_TRUE(Roundtrip(c));
    EXPECT_EQ(log.immediate, 1);
    EXPECT_EQ(b.releases, 1) << "wl_buffer.release is required with a release object too";
}

TEST_F(ServerTest, AFenceOfADestroyedSyncObjectIsDiscarded) {
    Client* c = Connect();
    wl_surface* surface = ZoneSurface(c, "#zone/a");
    zwp_linux_surface_synchronization_v1* sync =
            zwp_linux_explicit_synchronization_v1_get_synchronization(c->sync, surface);
    int fence = TempFile(0);
    ASSERT_GE(fence, 0);
    zwp_linux_surface_synchronization_v1_set_acquire_fence(sync, fence);
    close(fence);
    zwp_linux_surface_synchronization_v1_destroy(sync);
    ShmBuffer b;
    MakeShmBuffer(c, 4, 4, &b);
    wl_surface_attach(surface, b.buffer, 0, 0);
    wl_surface_commit(surface);
    ASSERT_TRUE(Roundtrip(c));
    std::vector<hws_event> events = TakeEvents();
    ASSERT_EQ(Count(events, HWS_EVENT_ZONE_COMMIT), 1u);
    EXPECT_EQ(events.back().acquire_fence_fd, -1) << "the fence went with the object";
}

TEST_F(ServerTest, ADmabufPlanePastTheEndOfItsFileIsRefused) {
    Client* c = Connect();
    ASSERT_NE(c->dmabuf, nullptr);
    constexpr uint32_t kXrgb8888 = 0x34325258u;
    int fd = TempFile(4 * 4 * 4);  // 4 x 4 pixels
    ASSERT_GE(fd, 0);

    zwp_linux_buffer_params_v1* fits = zwp_linux_dmabuf_v1_create_params(c->dmabuf);
    zwp_linux_buffer_params_v1_add(fits, fd, 0, 0, 16, 0, 0);
    wl_buffer* ok = zwp_linux_buffer_params_v1_create_immed(fits, 4, 4, kXrgb8888, 0);
    ASSERT_TRUE(Roundtrip(c));
    EXPECT_EQ(c->ProtocolError(), 0u);

    zwp_linux_buffer_params_v1* too_high = zwp_linux_dmabuf_v1_create_params(c->dmabuf);
    zwp_linux_buffer_params_v1_add(too_high, fd, 0, 0, 16, 0, 0);
    zwp_linux_buffer_params_v1_create_immed(too_high, 4, 8, kXrgb8888, 0);
    EXPECT_FALSE(Roundtrip(c));
    const wl_interface* where = nullptr;
    EXPECT_EQ(c->ProtocolError(&where),
              static_cast<uint32_t>(ZWP_LINUX_BUFFER_PARAMS_V1_ERROR_OUT_OF_BOUNDS));
    EXPECT_EQ(where, &zwp_linux_buffer_params_v1_interface);
    close(fd);
    (void)ok;
}

// ---- frame callbacks of surfaces that show nothing -------------------------------------------

TEST_F(ServerTest, ASurfaceWithoutAZoneIsAnsweredLateNotAtOnce) {
    ASSERT_EQ(hws_set_default_xdg_tag(server_, nullptr), 0);  // windows get no zone
    Client* c = Connect();
    Window w = MapWindow(c, "org.example.app");
    int done = 0;
    RequestFrame(w.surface, &done);
    wl_surface_commit(w.surface);
    ASSERT_TRUE(Roundtrip(c));
    EXPECT_EQ(done, 0) << "answered at once: a client drawing frame by frame would spin";
    std::this_thread::sleep_for(std::chrono::milliseconds(60));
    ASSERT_TRUE(Roundtrip(c));
    EXPECT_EQ(done, 1);
    EXPECT_TRUE(TakeEvents().empty());
}

TEST_F(ServerTest, AFrameRequestOfAZoneThatGoesAwayIsStillAnswered) {
    Client* c = Connect();
    wl_surface* surface = wl_compositor_create_surface(c->compositor);
    har_zone* zone = har_zone_manager_bind(c->zones, surface, "#zone/a");
    int done = 0;
    RequestFrame(surface, &done);
    wl_surface_commit(surface);
    ASSERT_TRUE(Roundtrip(c));
    har_zone_destroy(zone);  // the master never showed the frame
    ASSERT_TRUE(Roundtrip(c));
    std::this_thread::sleep_for(std::chrono::milliseconds(60));
    ASSERT_TRUE(Roundtrip(c));
    EXPECT_EQ(done, 1);
}

// ---- xdg-shell -------------------------------------------------------------------------------

TEST_F(ServerTest, AWindowIsAZoneFromItsFirstCommit) {
    Client* c = Connect();
    ASSERT_NE(c->wm_base, nullptr);
    MapWindow(c, "org.example.app");
    std::vector<hws_event> events = TakeEvents();
    ASSERT_EQ(Count(events, HWS_EVENT_ZONE_BOUND), 1u);
    for (const hws_event& e : events) {
        if (e.type == HWS_EVENT_ZONE_BOUND) {
            EXPECT_STREQ(e.tag, kDefaultTag);
        }
    }
}

TEST_F(ServerTest, ASecondToplevelIsAProtocolError) {
    Client* c = Connect();
    Window w = MapWindow(c, "org.example.app");
    xdg_surface_get_toplevel(w.xdg);
    EXPECT_FALSE(Roundtrip(c));
    const wl_interface* where = nullptr;
    EXPECT_EQ(c->ProtocolError(&where),
              static_cast<uint32_t>(XDG_SURFACE_ERROR_ALREADY_CONSTRUCTED));
    EXPECT_EQ(where, &xdg_surface_interface);
    Disconnect(c);
    std::vector<hws_event> events = TakeEvents();
    EXPECT_EQ(Count(events, HWS_EVENT_ZONE_BOUND), 1u);
    EXPECT_EQ(Count(events, HWS_EVENT_ZONE_UNBOUND), 1u);

    // The server goes on serving.
    Client* next = Connect();
    MapWindow(next, "org.example.next");
    EXPECT_EQ(Count(TakeEvents(), HWS_EVENT_ZONE_BOUND), 1u);
}

TEST_F(ServerTest, APopupOfAToplevelIsAProtocolError) {
    Client* c = Connect();
    Window w = MapWindow(c, "org.example.app");
    xdg_positioner* positioner = xdg_wm_base_create_positioner(c->wm_base);
    xdg_surface_get_popup(w.xdg, nullptr, positioner);
    EXPECT_FALSE(Roundtrip(c));
    EXPECT_EQ(c->ProtocolError(), static_cast<uint32_t>(XDG_SURFACE_ERROR_ALREADY_CONSTRUCTED));
}

TEST_F(ServerTest, ANewToplevelAfterTheFirstOneIsAZoneOfItsOwn) {
    Client* c = Connect();
    Window w = MapWindow(c, "org.example.app");
    xdg_toplevel_destroy(w.toplevel);
    ASSERT_TRUE(Roundtrip(c));
    w.toplevel = xdg_surface_get_toplevel(w.xdg);
    xdg_toplevel_set_app_id(w.toplevel, "org.example.app");
    wl_surface_commit(w.surface);
    ASSERT_TRUE(Roundtrip(c));
    std::vector<hws_event> events = TakeEvents();
    EXPECT_EQ(Count(events, HWS_EVENT_ZONE_BOUND), 2u);
    EXPECT_EQ(Count(events, HWS_EVENT_ZONE_UNBOUND), 1u);
}

// The objects of a window destroyed in every order, each followed by a request on what is
// left; then the client goes away. Every order ends with the zone bound once and unbound once,
// and nothing touches memory a destroyed object freed (the ASan build reports that).
class DestroyOrderTest : public ServerTest,
                         public ::testing::WithParamInterface<std::vector<int>> {};

TEST_P(DestroyOrderTest, TheWindowGoesAwayCleanly) {
    Client* c = Connect();
    Window w = MapWindow(c, "org.example.app");
    for (int object : GetParam()) {
        switch (object) {
            case 0:
                xdg_toplevel_destroy(w.toplevel);
                w.toplevel = nullptr;
                break;
            case 1:
                xdg_surface_destroy(w.xdg);
                w.xdg = nullptr;
                break;
            default:
                wl_surface_destroy(w.surface);
                w.surface = nullptr;
                break;
        }
        if (w.toplevel != nullptr) {
            xdg_toplevel_set_app_id(w.toplevel, "org.example.other");
            xdg_toplevel_set_title(w.toplevel, "still here");
        }
        if (w.surface != nullptr) {
            wl_surface_commit(w.surface);
        }
        ASSERT_TRUE(Roundtrip(c));
        EXPECT_EQ(c->ProtocolError(), 0u);
    }
    Disconnect(c);
    std::vector<hws_event> events = TakeEvents();
    EXPECT_EQ(Count(events, HWS_EVENT_ZONE_BOUND), 1u);
    EXPECT_EQ(Count(events, HWS_EVENT_ZONE_UNBOUND), 1u);
}

INSTANTIATE_TEST_SUITE_P(Orders, DestroyOrderTest,
                         ::testing::Values(std::vector<int>{0, 1, 2}, std::vector<int>{0, 2, 1},
                                           std::vector<int>{1, 0, 2}, std::vector<int>{1, 2, 0},
                                           std::vector<int>{2, 0, 1}, std::vector<int>{2, 1, 0},
                                           std::vector<int>{1}, std::vector<int>{2},
                                           std::vector<int>{}));

// ---- wl_seat ---------------------------------------------------------------------------------

TEST_F(ServerTest, PointerAndKeyboardRequestsAreAnswered) {
    // The seat offers touch only, but a client may still ask for the others and use them.
    Client* c = Connect();
    ASSERT_NE(c->seat, nullptr);
    wl_pointer* pointer = wl_seat_get_pointer(c->seat);
    wl_surface* cursor = wl_compositor_create_surface(c->compositor);
    wl_pointer_set_cursor(pointer, 0, cursor, 0, 0);
    wl_pointer_set_cursor(pointer, 0, nullptr, 0, 0);
    wl_keyboard* keyboard = wl_seat_get_keyboard(c->seat);
    ASSERT_TRUE(Roundtrip(c));
    wl_pointer_release(pointer);
    wl_keyboard_release(keyboard);
    ASSERT_TRUE(Roundtrip(c));
    EXPECT_EQ(c->ProtocolError(), 0u);
}


TEST_F(ServerTest, TwoZonesOfOneTagEachGetTheirUp) {
    // Two clients in one zone: the bridge sends every event of the tag to each of them.
    Client* first = Connect();
    Client* second = Connect();
    TouchLog first_log, second_log;
    ListenForTouch(first, &first_log);
    ListenForTouch(second, &second_log);
    ZoneSurface(first, "#zone/a");
    ZoneSurface(second, "#zone/a");
    ASSERT_TRUE(Roundtrip(first));
    ASSERT_TRUE(Roundtrip(second));
    std::vector<hws_zone*> zones = BoundZones(TakeEvents());
    ASSERT_EQ(zones.size(), 2u);
    for (uint32_t phase : {HWS_TOUCH_DOWN, HWS_TOUCH_MOTION, HWS_TOUCH_UP}) {
        for (hws_zone* zone : zones) {
            hws_zone_touch(zone, phase, 295, 1.0, 2.0, 0);
        }
    }
    Exchange();
    const std::vector<std::string> sequence = {"down 0", "motion 0", "up 0"};
    EXPECT_EQ(first_log.events, sequence);
    EXPECT_EQ(second_log.events, sequence);
}

TEST_F(ServerTest, ADownTakesTheLowestFreeSlot) {
    Client* c = Connect();
    TouchLog log;
    ListenForTouch(c, &log);
    ZoneSurface(c, "#zone/a");
    ASSERT_TRUE(Roundtrip(c));
    std::vector<hws_zone*> zones = BoundZones(TakeEvents());
    ASSERT_EQ(zones.size(), 1u);
    hws_zone_touch(zones[0], HWS_TOUCH_DOWN, 295, 0, 0, 0);
    hws_zone_touch(zones[0], HWS_TOUCH_DOWN, 296, 0, 0, 0);
    hws_zone_touch(zones[0], HWS_TOUCH_UP, 295, 0, 0, 0);
    hws_zone_touch(zones[0], HWS_TOUCH_DOWN, 297, 0, 0, 0);
    hws_zone_touch(zones[0], HWS_TOUCH_MOTION, 296, 0, 0, 0);
    // a motion of a touch the zone never got is dropped
    hws_zone_touch(zones[0], HWS_TOUCH_MOTION, 400, 0, 0, 0);
    Exchange();
    const std::vector<std::string> expected = {"down 0", "down 1", "up 0", "down 0", "motion 1"};
    EXPECT_EQ(log.events, expected);
}

TEST_F(ServerTest, AnEleventhFingerCancelsTheOthersFirst) {
    Client* c = Connect();
    TouchLog log;
    ListenForTouch(c, &log);
    ZoneSurface(c, "#zone/a");
    ASSERT_TRUE(Roundtrip(c));
    std::vector<hws_zone*> zones = BoundZones(TakeEvents());
    ASSERT_EQ(zones.size(), 1u);
    for (int32_t finger = 0; finger < 11; finger++) {
        hws_zone_touch(zones[0], HWS_TOUCH_DOWN, 100 + finger, 0, 0, 0);
    }
    Exchange();
    ASSERT_EQ(log.events.size(), 12u);
    EXPECT_EQ(log.events[9], "down 9");
    EXPECT_EQ(log.events[10], "cancel");
    EXPECT_EQ(log.events[11], "down 0");
}

TEST_F(ServerTest, ACancelEndsTheTouchesOfItsZonesClientOnly) {
    Client* first = Connect();
    Client* second = Connect();
    TouchLog first_log, second_log;
    ListenForTouch(first, &first_log);
    ListenForTouch(second, &second_log);
    ZoneSurface(first, "#zone/a");
    ZoneSurface(second, "#zone/b");
    ASSERT_TRUE(Roundtrip(first));
    ASSERT_TRUE(Roundtrip(second));
    std::vector<hws_event> events = TakeEvents();
    hws_zone* a = BoundZone(events, "#zone/a");
    hws_zone* b = BoundZone(events, "#zone/b");
    ASSERT_NE(a, nullptr);
    ASSERT_NE(b, nullptr);
    hws_zone_touch(a, HWS_TOUCH_DOWN, 7, 0, 0, 0);
    hws_zone_touch(b, HWS_TOUCH_DOWN, 8, 0, 0, 0);
    hws_zone_touch(a, HWS_TOUCH_CANCEL, 0, 0, 0, 0);
    hws_zone_touch(b, HWS_TOUCH_UP, 8, 0, 0, 0);
    Exchange();
    EXPECT_EQ(first_log.events, (std::vector<std::string>{"down 0", "cancel"}));
    EXPECT_EQ(second_log.events, (std::vector<std::string>{"down 0", "up 0"}));
}

TEST_F(ServerTest, AZoneThatGoesAwayMidTouchCancelsItsTouches) {
    Client* c = Connect();
    TouchLog log;
    ListenForTouch(c, &log);
    wl_surface* gone = ZoneSurface(c, "#zone/a");
    ASSERT_TRUE(Roundtrip(c));
    std::vector<hws_zone*> zones = BoundZones(TakeEvents());
    ASSERT_EQ(zones.size(), 1u);
    hws_zone_touch(zones[0], HWS_TOUCH_DOWN, 5, 0, 0, 0);
    wl_surface_destroy(gone);
    ASSERT_TRUE(Roundtrip(c));
    TakeEvents();  // UNBOUND: no up will come for the surface

    ZoneSurface(c, "#zone/a");
    ASSERT_TRUE(Roundtrip(c));
    zones = BoundZones(TakeEvents());
    ASSERT_EQ(zones.size(), 1u);
    hws_zone_touch(zones[0], HWS_TOUCH_DOWN, 6, 0, 0, 0);
    Exchange();
    EXPECT_EQ(log.events, (std::vector<std::string>{"down 0", "cancel", "down 0"}));
}

TEST_F(ServerTest, OneClientWithTwoZonesOfATagGetsEachFingerOnce) {
    // xdg_default_tag puts every window of a browser on one tag.
    Client* c = Connect();
    TouchLog log;
    ListenForTouch(c, &log);
    ZoneSurface(c, "#zone/a");
    ZoneSurface(c, "#zone/a");
    ASSERT_TRUE(Roundtrip(c));
    std::vector<hws_zone*> zones = BoundZones(TakeEvents());
    ASSERT_EQ(zones.size(), 2u);
    for (uint32_t phase : {HWS_TOUCH_DOWN, HWS_TOUCH_MOTION, HWS_TOUCH_UP}) {
        for (hws_zone* zone : zones) {
            hws_zone_touch(zone, phase, 295, 1.0, 2.0, 0);
        }
    }
    Exchange();
    EXPECT_EQ(log.events, (std::vector<std::string>{"down 0", "motion 0", "up 0"}));
}

TEST_F(ServerTest, TwoFingersOnTwoZonesOfOneClientHaveTwoIds) {
    Client* c = Connect();
    TouchLog log;
    ListenForTouch(c, &log);
    ZoneSurface(c, "#zone/a");
    ZoneSurface(c, "#zone/b");
    ASSERT_TRUE(Roundtrip(c));
    std::vector<hws_event> events = TakeEvents();
    hws_zone* a = BoundZone(events, "#zone/a");
    hws_zone* b = BoundZone(events, "#zone/b");
    ASSERT_NE(a, nullptr);
    ASSERT_NE(b, nullptr);
    hws_zone_touch(a, HWS_TOUCH_DOWN, 10, 0, 0, 0);
    hws_zone_touch(b, HWS_TOUCH_DOWN, 11, 0, 0, 0);
    hws_zone_touch(a, HWS_TOUCH_UP, 10, 0, 0, 0);
    hws_zone_touch(b, HWS_TOUCH_UP, 11, 0, 0, 0);
    Exchange();
    EXPECT_EQ(log.events, (std::vector<std::string>{"down 0", "down 1", "up 0", "up 1"}));
}

}  // namespace
