// Older Windows 10 builds throw C++ exceptions from CreateForWindow instead of
// returning HRESULT (microsoft/windows-rs#2572). Never unwind through Rust frames.
#include <windows.h>
#include <roapi.h>
#include <windows.graphics.capture.interop.h>

extern "C" HRESULT casual_capture_item(void* target, int monitor, const GUID* iid, void** item) noexcept {
    *item = nullptr;
    IGraphicsCaptureItemInterop* factory = nullptr;
    HSTRING name = nullptr;
    constexpr wchar_t class_name[] = L"Windows.Graphics.Capture.GraphicsCaptureItem";
    HRESULT result = WindowsCreateString(class_name, static_cast<UINT32>(_countof(class_name) - 1), &name);
    if (FAILED(result)) return result;
    try {
        result = RoGetActivationFactory(name, __uuidof(IGraphicsCaptureItemInterop), reinterpret_cast<void**>(&factory));
        if (SUCCEEDED(result)) {
            result = monitor ? factory->CreateForMonitor(static_cast<HMONITOR>(target), *iid, item)
                             : factory->CreateForWindow(static_cast<HWND>(target), *iid, item);
        }
    } catch (...) {
        result = E_INVALIDARG;
        *item = nullptr;
    }
    if (factory) factory->Release();
    WindowsDeleteString(name);
    return result;
}

extern "C" int casual_desktop_available() noexcept {
    HDESK input = OpenInputDesktop(0, FALSE, DESKTOP_READOBJECTS);
    if (!input) return 0;
    wchar_t input_name[256] = {}, current_name[256] = {};
    DWORD needed = 0;
    BOOL ok = GetUserObjectInformationW(input, UOI_NAME, input_name, sizeof(input_name), &needed)
        && GetUserObjectInformationW(GetThreadDesktop(GetCurrentThreadId()), UOI_NAME, current_name, sizeof(current_name), &needed);
    CloseDesktop(input);
    return ok && lstrcmpiW(input_name, current_name) == 0;
}

extern "C" unsigned long long casual_clock_hns() noexcept {
    LARGE_INTEGER value, frequency;
    QueryPerformanceCounter(&value);
    QueryPerformanceFrequency(&frequency);
    return (value.QuadPart / frequency.QuadPart) * 10000000ULL
        + (value.QuadPart % frequency.QuadPart) * 10000000ULL / frequency.QuadPart;
}

// Keep conversion outside the debug Rust per-pixel loop. The routine is compiled
// optimized, uses limited-range BT.709, and owns no persistent buffers or threads.
extern "C" void casual_bgra_nv12(const unsigned char* src, unsigned char* dst, unsigned int w, unsigned int h) noexcept {
    auto clamp = [](int value, int low, int high) { return value < low ? low : value > high ? high : value; };
    for (unsigned int y = 0; y < h; y += 2) {
        for (unsigned int x = 0; x < w; x += 2) {
            int r = 0, g = 0, b = 0;
            for (unsigned int dy = 0; dy < 2; ++dy) {
                for (unsigned int dx = 0; dx < 2; ++dx) {
                    const auto* pixel = src + ((y + dy) * w + x + dx) * 4;
                    dst[(y + dy) * w + x + dx] = static_cast<unsigned char>(clamp(((47 * pixel[2] + 157 * pixel[1] + 16 * pixel[0] + 128) >> 8) + 16, 16, 235));
                    b += pixel[0]; g += pixel[1]; r += pixel[2];
                }
            }
            unsigned int offset = w * h + (y / 2) * w + x;
            dst[offset] = static_cast<unsigned char>(clamp(((-26*r - 87*g + 112*b + 512) >> 10) + 128, 16, 240));
            dst[offset + 1] = static_cast<unsigned char>(clamp(((112*r - 102*g - 10*b + 512) >> 10) + 128, 16, 240));
        }
    }
}
