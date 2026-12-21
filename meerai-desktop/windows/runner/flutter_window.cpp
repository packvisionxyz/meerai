#include "flutter_window.h"

#include <flutter/standard_method_codec.h>
#include <shellapi.h>

#include <atomic>
#include <optional>
#include <string>
#include <vector>

#include "flutter/generated_plugin_registrant.h"

namespace {

std::string WideToUtf8(const std::wstring& wide) {
  if (wide.empty()) return {};
  int size = ::WideCharToMultiByte(CP_UTF8, 0, wide.c_str(),
                                   static_cast<int>(wide.size()), nullptr, 0,
                                   nullptr, nullptr);
  if (size <= 0) return {};
  std::string utf8(static_cast<size_t>(size), '\0');
  ::WideCharToMultiByte(CP_UTF8, 0, wide.c_str(),
                        static_cast<int>(wide.size()), utf8.data(), size,
                        nullptr, nullptr);
  return utf8;
}

class FileDropTarget final : public IDropTarget {
 public:
  FileDropTarget(
      HWND hwnd,
      flutter::MethodChannel<flutter::EncodableValue>* channel)
      : hwnd_(hwnd), channel_(channel) {}

  HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid,
                                           void** ppv_object) override {
    if (!ppv_object) return E_POINTER;
    if (riid == IID_IUnknown || riid == IID_IDropTarget) {
      *ppv_object = static_cast<IDropTarget*>(this);
      AddRef();
      return S_OK;
    }
    *ppv_object = nullptr;
    return E_NOINTERFACE;
  }

  ULONG STDMETHODCALLTYPE AddRef() override {
    return static_cast<ULONG>(ref_count_.fetch_add(1) + 1);
  }

  ULONG STDMETHODCALLTYPE Release() override {
    ULONG count = static_cast<ULONG>(ref_count_.fetch_sub(1) - 1);
    if (count == 0) delete this;
    return count;
  }

  HRESULT STDMETHODCALLTYPE DragEnter(IDataObject* data_obj, DWORD key_state,
                                      POINTL pt, DWORD* effect) override {
    if (!effect) return E_POINTER;
    int count = 0;
    bool has_dir = false;
    accepting_ = InspectDataObject(data_obj, &count, &has_dir);
    if (!accepting_) {
      *effect = DROPEFFECT_NONE;
      return S_OK;
    }
    *effect = DROPEFFECT_COPY;
    InvokeHover("dragEntered", pt, count, has_dir);
    return S_OK;
  }

  HRESULT STDMETHODCALLTYPE DragOver(DWORD key_state, POINTL pt,
                                     DWORD* effect) override {
    if (!effect) return E_POINTER;
    if (!accepting_) {
      *effect = DROPEFFECT_NONE;
      return S_OK;
    }
    *effect = DROPEFFECT_COPY;
    InvokeHover("dragUpdated", pt, last_count_, last_has_dir_);
    return S_OK;
  }

  HRESULT STDMETHODCALLTYPE DragLeave() override {
    accepting_ = false;
    last_count_ = 0;
    last_has_dir_ = false;
    if (channel_) {
      channel_->InvokeMethod("dragExited", nullptr);
    }
    return S_OK;
  }

  HRESULT STDMETHODCALLTYPE Drop(IDataObject* data_obj, DWORD key_state,
                                 POINTL pt, DWORD* effect) override {
    if (!effect) return E_POINTER;
    std::vector<std::string> paths = ExtractPaths(data_obj);
    accepting_ = false;
    last_count_ = 0;
    last_has_dir_ = false;
    if (paths.empty()) {
      *effect = DROPEFFECT_NONE;
      if (channel_) {
        channel_->InvokeMethod("dragExited", nullptr);
      }
      return S_OK;
    }
    *effect = DROPEFFECT_COPY;
    if (channel_) {
      auto [x, y] = ToLogicalClientPoint(pt);
      flutter::EncodableList encoded_paths;
      encoded_paths.reserve(paths.size());
      for (const auto& path : paths) {
        encoded_paths.emplace_back(path);
      }
      flutter::EncodableMap payload;
      payload[flutter::EncodableValue("paths")] =
          flutter::EncodableValue(encoded_paths);
      payload[flutter::EncodableValue("x")] = flutter::EncodableValue(x);
      payload[flutter::EncodableValue("y")] = flutter::EncodableValue(y);
      channel_->InvokeMethod(
          "filesDropped",
          std::make_unique<flutter::EncodableValue>(payload));
    }
    return S_OK;
  }

  void DetachChannel() { channel_ = nullptr; }

 private:
  std::pair<double, double> ToLogicalClientPoint(POINTL pt) const {
    POINT client{pt.x, pt.y};
    ::ScreenToClient(hwnd_, &client);
    double scale = 1.0;
    UINT dpi = ::GetDpiForWindow(hwnd_);
    if (dpi > 0) scale = static_cast<double>(dpi) / 96.0;
    return {static_cast<double>(client.x) / scale,
            static_cast<double>(client.y) / scale};
  }

  bool InspectDataObject(IDataObject* data_obj, int* out_count,
                         bool* out_has_dir) {
    *out_count = 0;
    *out_has_dir = false;
    if (!data_obj) return false;
    FORMATETC fmt{CF_HDROP, nullptr, DVASPECT_CONTENT, -1, TYMED_HGLOBAL};
    STGMEDIUM stg{};
    if (FAILED(data_obj->GetData(&fmt, &stg))) return false;
    HDROP hdrop = static_cast<HDROP>(::GlobalLock(stg.hGlobal));
    if (hdrop) {
      UINT count = ::DragQueryFileW(hdrop, 0xFFFFFFFF, nullptr, 0);
      *out_count = static_cast<int>(count);
      for (UINT i = 0; i < count; ++i) {
        UINT len = ::DragQueryFileW(hdrop, i, nullptr, 0);
        if (len == 0) continue;
        std::wstring wide(len + 1, L'\0');
        ::DragQueryFileW(hdrop, i, wide.data(), len + 1);
        DWORD attrs = ::GetFileAttributesW(wide.c_str());
        if (attrs != INVALID_FILE_ATTRIBUTES &&
            (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0) {
          *out_has_dir = true;
          break;
        }
      }
      ::GlobalUnlock(stg.hGlobal);
    }
    ::ReleaseStgMedium(&stg);
    last_count_ = *out_count;
    last_has_dir_ = *out_has_dir;
    return *out_count > 0;
  }

  std::vector<std::string> ExtractPaths(IDataObject* data_obj) const {
    std::vector<std::string> paths;
    if (!data_obj) return paths;
    FORMATETC fmt{CF_HDROP, nullptr, DVASPECT_CONTENT, -1, TYMED_HGLOBAL};
    STGMEDIUM stg{};
    if (FAILED(data_obj->GetData(&fmt, &stg))) return paths;
    HDROP hdrop = static_cast<HDROP>(::GlobalLock(stg.hGlobal));
    if (hdrop) {
      UINT count = ::DragQueryFileW(hdrop, 0xFFFFFFFF, nullptr, 0);
      paths.reserve(count);
      for (UINT i = 0; i < count; ++i) {
        UINT len = ::DragQueryFileW(hdrop, i, nullptr, 0);
        if (len == 0) continue;
        std::wstring wide(len + 1, L'\0');
        UINT copied = ::DragQueryFileW(hdrop, i, wide.data(), len + 1);
        if (copied > 0) {
          wide.resize(copied);
          std::string utf8 = WideToUtf8(wide);
          if (!utf8.empty()) paths.push_back(std::move(utf8));
        }
      }
      ::GlobalUnlock(stg.hGlobal);
    }
    ::ReleaseStgMedium(&stg);
    return paths;
  }

  void InvokeHover(const char* method, POINTL pt, int count, bool has_dir) {
    if (!channel_) return;
    auto [x, y] = ToLogicalClientPoint(pt);
    flutter::EncodableMap payload;
    payload[flutter::EncodableValue("x")] = flutter::EncodableValue(x);
    payload[flutter::EncodableValue("y")] = flutter::EncodableValue(y);
    payload[flutter::EncodableValue("count")] = flutter::EncodableValue(count);
    payload[flutter::EncodableValue("hasDirectory")] =
        flutter::EncodableValue(has_dir);
    channel_->InvokeMethod(
        method, std::make_unique<flutter::EncodableValue>(payload));
  }

  std::atomic<long> ref_count_{1};
  HWND hwnd_;
  flutter::MethodChannel<flutter::EncodableValue>* channel_;
  bool accepting_ = false;
  int last_count_ = 0;
  bool last_has_dir_ = false;
};

}

FlutterWindow::FlutterWindow(const flutter::DartProject& project)
    : project_(project) {}

FlutterWindow::~FlutterWindow() {}

bool FlutterWindow::OnCreate() {
  if (!Win32Window::OnCreate()) {
    return false;
  }

  RECT frame = GetClientArea();

  flutter_controller_ = std::make_unique<flutter::FlutterViewController>(
      frame.right - frame.left, frame.bottom - frame.top, project_);
  if (!flutter_controller_->engine() || !flutter_controller_->view()) {
    return false;
  }
  RegisterPlugins(flutter_controller_->engine());
  SetChildContent(flutter_controller_->view()->GetNativeWindow());

  file_drop_channel_ =
      std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
          flutter_controller_->engine()->messenger(), "meerai/file_drop",
          &flutter::StandardMethodCodec::GetInstance());
  drop_hwnd_ = flutter_controller_->view()->GetNativeWindow();
  if (!drop_hwnd_) drop_hwnd_ = GetHandle();
  if (drop_hwnd_) {
    auto* target = new FileDropTarget(drop_hwnd_, file_drop_channel_.get());
    if (SUCCEEDED(::RegisterDragDrop(drop_hwnd_, target))) {
      drop_target_ = target;
    } else {
      target->Release();
      drop_hwnd_ = nullptr;
    }
  }

  flutter_controller_->engine()->SetNextFrameCallback([&]() {
    this->Show();
  });

  flutter_controller_->ForceRedraw();

  return true;
}

void FlutterWindow::OnDestroy() {
  if (drop_target_) {
    static_cast<FileDropTarget*>(drop_target_)->DetachChannel();
    if (drop_hwnd_) {
      ::RevokeDragDrop(drop_hwnd_);
      drop_hwnd_ = nullptr;
    }
    drop_target_->Release();
    drop_target_ = nullptr;
  }
  file_drop_channel_ = nullptr;
  if (flutter_controller_) {
    flutter_controller_ = nullptr;
  }

  Win32Window::OnDestroy();
}

LRESULT
FlutterWindow::MessageHandler(HWND hwnd, UINT const message,
                              WPARAM const wparam,
                              LPARAM const lparam) noexcept {
  if (flutter_controller_) {
    std::optional<LRESULT> result =
        flutter_controller_->HandleTopLevelWindowProc(hwnd, message, wparam,
                                                      lparam);
    if (result) {
      return *result;
    }
  }

  switch (message) {
    case WM_FONTCHANGE:
      flutter_controller_->engine()->ReloadSystemFonts();
      break;
  }

  return Win32Window::MessageHandler(hwnd, message, wparam, lparam);
}
