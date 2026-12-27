#include "flutter_window.h"

#include <flutter/standard_method_codec.h>
#include <shellapi.h>
#include <shlobj.h>
#include <wininet.h>

#include <algorithm>
#include <atomic>
#include <optional>
#include <string>
#include <vector>

#include "flutter/generated_plugin_registrant.h"
#include "resource.h"

namespace {

constexpr UINT kMeeraiNotificationIconId = 0x4D45;
constexpr UINT kMeeraiNotificationCallbackMsg = WM_APP + 0x4D;

void CopyWideTruncated(wchar_t* dest, size_t dest_count,
                       const std::wstring& src) {
  if (dest == nullptr || dest_count == 0) return;
  const size_t copy_len = (std::min)(src.size(), dest_count - 1);
  if (copy_len > 0) {
    memcpy(dest, src.data(), copy_len * sizeof(wchar_t));
  }
  dest[copy_len] = L'\0';
}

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

std::wstring Utf8ToWide(const std::string& utf8) {
  if (utf8.empty()) return {};
  int size = ::MultiByteToWideChar(CP_UTF8, 0, utf8.c_str(),
                                   static_cast<int>(utf8.size()), nullptr, 0);
  if (size <= 0) return {};
  std::wstring wide(static_cast<size_t>(size), L'\0');
  ::MultiByteToWideChar(CP_UTF8, 0, utf8.c_str(),
                        static_cast<int>(utf8.size()), wide.data(), size);
  return wide;
}

std::string FilePathToUri(const std::string& path) {
  std::wstring wide = Utf8ToWide(path);
  if (wide.empty()) return {};
  DWORD len = INTERNET_MAX_URL_LENGTH;
  std::wstring uri(len, L'\0');
  HRESULT hr = ::UrlCreateFromPathW(wide.c_str(), uri.data(), &len, 0);
  if (FAILED(hr)) return {};
  uri.resize(len);
  return WideToUtf8(uri);
}

std::string UriToFilePath(const std::string& uri) {
  std::wstring wide = Utf8ToWide(uri);
  if (wide.empty()) return {};
  DWORD len = MAX_PATH;
  std::wstring path(len, L'\0');
  HRESULT hr = ::PathCreateFromUrlW(wide.c_str(), path.data(), &len, 0);
  if (hr == E_POINTER) {
    path.resize(len + 1);
    hr = ::PathCreateFromUrlW(wide.c_str(), path.data(), &len, 0);
  }
  if (FAILED(hr)) return {};
  path.resize(len);
  return WideToUtf8(path);
}

bool WriteFileClipboard(HWND hwnd, const std::vector<std::string>& paths,
                        bool is_cut) {
  if (paths.empty()) return false;
  std::vector<std::wstring> wide_paths;
  wide_paths.reserve(paths.size());
  size_t total_chars = 1;
  std::string file_list;
  for (const auto& path : paths) {
    std::wstring wide = Utf8ToWide(path);
    if (wide.empty()) continue;
    total_chars += wide.size() + 1;
    wide_paths.push_back(std::move(wide));
    std::string uri = FilePathToUri(path);
    if (!uri.empty()) {
      if (!file_list.empty()) file_list.push_back('\n');
      file_list += uri;
    }
  }
  if (wide_paths.empty()) return false;

  if (!::OpenClipboard(hwnd)) return false;
  ::EmptyClipboard();

  bool ok = false;
  const SIZE_T drop_size = sizeof(DROPFILES) + total_chars * sizeof(wchar_t);
  HGLOBAL hdrop = ::GlobalAlloc(GHND, drop_size);
  if (hdrop) {
    auto* df = static_cast<DROPFILES*>(::GlobalLock(hdrop));
    if (df) {
      df->pFiles = sizeof(DROPFILES);
      df->fWide = TRUE;
      wchar_t* cursor =
          reinterpret_cast<wchar_t*>(reinterpret_cast<BYTE*>(df) + sizeof(DROPFILES));
      for (const auto& wide : wide_paths) {
        memcpy(cursor, wide.c_str(), (wide.size() + 1) * sizeof(wchar_t));
        cursor += wide.size() + 1;
      }
      *cursor = L'\0';
      ::GlobalUnlock(hdrop);
      if (::SetClipboardData(CF_HDROP, hdrop) != nullptr) {
        ok = true;
      } else {
        ::GlobalFree(hdrop);
      }
    } else {
      ::GlobalFree(hdrop);
    }
  }

  UINT effect_fmt = ::RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT);
  if (effect_fmt != 0) {
    HGLOBAL heffect = ::GlobalAlloc(GHND, sizeof(DWORD));
    if (heffect) {
      auto* effect = static_cast<DWORD*>(::GlobalLock(heffect));
      if (effect) {
        *effect = is_cut ? DROPEFFECT_MOVE : DROPEFFECT_COPY;
        ::GlobalUnlock(heffect);
        if (::SetClipboardData(effect_fmt, heffect) == nullptr) {
          ::GlobalFree(heffect);
        }
      } else {
        ::GlobalFree(heffect);
      }
    }
  }

  UINT list_fmt = ::RegisterClipboardFormatW(L"code/file-list");
  if (list_fmt != 0 && !file_list.empty()) {
    HGLOBAL hlist = ::GlobalAlloc(GHND, file_list.size() + 1);
    if (hlist) {
      char* buf = static_cast<char*>(::GlobalLock(hlist));
      if (buf) {
        memcpy(buf, file_list.c_str(), file_list.size() + 1);
        ::GlobalUnlock(hlist);
        if (::SetClipboardData(list_fmt, hlist) == nullptr) {
          ::GlobalFree(hlist);
        }
      } else {
        ::GlobalFree(hlist);
      }
    }
  }

  ::CloseClipboard();
  return ok;
}

flutter::EncodableMap ReadFileClipboard(HWND hwnd) {
  std::vector<std::string> paths;
  bool is_cut = false;
  if (::OpenClipboard(hwnd)) {
    HANDLE hdata = ::GetClipboardData(CF_HDROP);
    if (hdata) {
      HDROP hdrop = static_cast<HDROP>(::GlobalLock(hdata));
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
        ::GlobalUnlock(hdata);
      }
    }
    if (paths.empty()) {
      UINT list_fmt = ::RegisterClipboardFormatW(L"code/file-list");
      HANDLE hlist = list_fmt != 0 ? ::GetClipboardData(list_fmt) : nullptr;
      if (hlist) {
        const char* raw = static_cast<const char*>(::GlobalLock(hlist));
        if (raw) {
          size_t max_len = ::GlobalSize(hlist);
          std::string text(raw, strnlen(raw, max_len));
          ::GlobalUnlock(hlist);
          size_t start = 0;
          while (start < text.size()) {
            size_t end = text.find('\n', start);
            std::string line = end == std::string::npos
                                   ? text.substr(start)
                                   : text.substr(start, end - start);
            while (!line.empty() &&
                   (line.back() == '\r' || line.back() == ' ')) {
              line.pop_back();
            }
            if (!line.empty()) {
              std::string path = UriToFilePath(line);
              if (!path.empty()) paths.push_back(std::move(path));
            }
            if (end == std::string::npos) break;
            start = end + 1;
          }
        }
      }
    }
    UINT effect_fmt = ::RegisterClipboardFormatW(CFSTR_PREFERREDDROPEFFECT);
    HANDLE heffect = effect_fmt != 0 ? ::GetClipboardData(effect_fmt) : nullptr;
    if (heffect) {
      auto* effect = static_cast<DWORD*>(::GlobalLock(heffect));
      if (effect) {
        is_cut = (*effect & DROPEFFECT_MOVE) != 0;
        ::GlobalUnlock(heffect);
      }
    }
    ::CloseClipboard();
  }

  flutter::EncodableList encoded_paths;
  encoded_paths.reserve(paths.size());
  for (const auto& path : paths) {
    encoded_paths.emplace_back(path);
  }
  flutter::EncodableMap map;
  map[flutter::EncodableValue("paths")] = flutter::EncodableValue(encoded_paths);
  map[flutter::EncodableValue("operation")] =
      flutter::EncodableValue(is_cut ? "cut" : "copy");
  map[flutter::EncodableValue("changeCount")] =
      flutter::EncodableValue(static_cast<int64_t>(::GetClipboardSequenceNumber()));
  return map;
}

void HandleFileOpsCall(
    HWND hwnd,
    const flutter::MethodCall<flutter::EncodableValue>& call,
    std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result) {
  const auto* args = std::get_if<flutter::EncodableMap>(call.arguments());
  const std::string& method = call.method_name();
  if (method == "writeFileClipboard") {
    std::vector<std::string> paths;
    bool is_cut = false;
    if (args) {
      auto pit = args->find(flutter::EncodableValue("paths"));
      if (pit != args->end()) {
        if (const auto* list = std::get_if<flutter::EncodableList>(&pit->second)) {
          for (const auto& item : *list) {
            if (const auto* s = std::get_if<std::string>(&item)) {
              if (!s->empty()) paths.push_back(*s);
            }
          }
        }
      }
      auto oit = args->find(flutter::EncodableValue("operation"));
      if (oit != args->end()) {
        if (const auto* op = std::get_if<std::string>(&oit->second)) {
          is_cut = (*op == "cut");
        }
      }
    }
    bool ok = WriteFileClipboard(hwnd, paths, is_cut);
    flutter::EncodableMap res;
    res[flutter::EncodableValue("ok")] = flutter::EncodableValue(ok);
    res[flutter::EncodableValue("changeCount")] =
        flutter::EncodableValue(static_cast<int64_t>(::GetClipboardSequenceNumber()));
    result->Success(flutter::EncodableValue(res));
    return;
  }
  if (method == "readFileClipboard") {
    result->Success(flutter::EncodableValue(ReadFileClipboard(hwnd)));
    return;
  }
  if (method == "clearFileClipboardIfUnchanged") {
    bool cleared = false;
    if (args) {
      auto cit = args->find(flutter::EncodableValue("changeCount"));
      if (cit != args->end()) {
        int64_t expected = -1;
        if (const auto* v64 = std::get_if<int64_t>(&cit->second)) {
          expected = *v64;
        } else if (const auto* v32 = std::get_if<int32_t>(&cit->second)) {
          expected = *v32;
        }
        if (expected >= 0 &&
            static_cast<int64_t>(::GetClipboardSequenceNumber()) == expected) {
          if (::OpenClipboard(hwnd)) {
            ::EmptyClipboard();
            ::CloseClipboard();
            cleared = true;
          }
        }
      }
    }
    result->Success(flutter::EncodableValue(cleared));
    return;
  }
  if (method == "revealInFileManager") {
    bool ok = false;
    if (args) {
      auto pit = args->find(flutter::EncodableValue("path"));
      if (pit != args->end()) {
        if (const auto* s = std::get_if<std::string>(&pit->second)) {
          std::wstring wide = Utf8ToWide(*s);
          if (!wide.empty()) {
            std::wstring params = L"/select,\"" + wide + L"\"";
            HINSTANCE res = ::ShellExecuteW(nullptr, L"open", L"explorer.exe",
                                            params.c_str(), nullptr,
                                            SW_SHOWNORMAL);
            ok = reinterpret_cast<intptr_t>(res) > 32;
          }
        }
      }
    }
    result->Success(flutter::EncodableValue(ok));
    return;
  }
  if (method == "moveToTrash") {
    bool ok = false;
    if (args) {
      auto pit = args->find(flutter::EncodableValue("path"));
      if (pit != args->end()) {
        if (const auto* s = std::get_if<std::string>(&pit->second)) {
          std::wstring wide = Utf8ToWide(*s);
          if (!wide.empty()) {
            wide.push_back(L'\0');
            wide.push_back(L'\0');
            SHFILEOPSTRUCTW op{};
            op.wFunc = FO_DELETE;
            op.pFrom = wide.c_str();
            op.fFlags = FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI |
                        FOF_SILENT;
            ok = (::SHFileOperationW(&op) == 0) && !op.fAnyOperationsAborted;
          }
        }
      }
    }
    result->Success(flutter::EncodableValue(ok));
    return;
  }
  result->NotImplemented();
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

  file_ops_channel_ =
      std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
          flutter_controller_->engine()->messenger(), "meerai/file_ops",
          &flutter::StandardMethodCodec::GetInstance());
  HWND ops_hwnd = GetHandle();
  file_ops_channel_->SetMethodCallHandler(
      [ops_hwnd](const flutter::MethodCall<flutter::EncodableValue>& call,
                 std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>>
                     result) {
        HandleFileOpsCall(ops_hwnd, call, std::move(result));
      });

  notifications_channel_ =
      std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
          flutter_controller_->engine()->messenger(), "meerai/notifications",
          &flutter::StandardMethodCodec::GetInstance());
  notifications_channel_->SetMethodCallHandler(
      [this](const flutter::MethodCall<flutter::EncodableValue>& call,
             std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>>
                 result) {
        if (call.method_name() != "show") {
          result->NotImplemented();
          return;
        }
        std::string id;
        std::string title;
        std::string body;
        if (const auto* args =
                std::get_if<flutter::EncodableMap>(call.arguments())) {
          auto read_str = [&](const char* key) -> std::string {
            auto it = args->find(flutter::EncodableValue(key));
            if (it == args->end()) return {};
            if (const auto* s = std::get_if<std::string>(&it->second)) {
              return *s;
            }
            return {};
          };
          id = read_str("id");
          title = read_str("title");
          body = read_str("body");
        }
        const bool ok =
            !title.empty() && ShowNativeNotification(id, title, body);
        result->Success(flutter::EncodableValue(ok));
      });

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
  ClearNotificationIcon();
  notifications_channel_ = nullptr;
  file_ops_channel_ = nullptr;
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
    case kMeeraiNotificationCallbackMsg: {
      const UINT event = static_cast<UINT>(lparam);
      const UINT low_event = LOWORD(lparam);
      if (event == NIN_BALLOONUSERCLICK || low_event == NIN_BALLOONUSERCLICK) {
        if (::IsIconic(hwnd)) {
          ::ShowWindow(hwnd, SW_RESTORE);
        } else {
          ::ShowWindow(hwnd, SW_SHOW);
        }
        ::SetForegroundWindow(hwnd);
        const std::string clicked_id = last_notification_id_;
        ClearNotificationIcon();
        if (notifications_channel_) {
          notifications_channel_->InvokeMethod(
              "notificationClicked",
              std::make_unique<flutter::EncodableValue>(clicked_id));
        }
        return 0;
      }
      if (event == NIN_BALLOONTIMEOUT || low_event == NIN_BALLOONTIMEOUT ||
          event == NIN_BALLOONHIDE || low_event == NIN_BALLOONHIDE) {
        ClearNotificationIcon();
        return 0;
      }
      break;
    }
  }

  return Win32Window::MessageHandler(hwnd, message, wparam, lparam);
}

bool FlutterWindow::ShowNativeNotification(const std::string& id,
                                           const std::string& title,
                                           const std::string& body) {
  HWND hwnd = GetHandle();
  if (!hwnd) return false;
  NOTIFYICONDATAW nid = {};
  nid.cbSize = sizeof(nid);
  nid.hWnd = hwnd;
  nid.uID = kMeeraiNotificationIconId;
  nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_INFO;
  nid.uCallbackMessage = kMeeraiNotificationCallbackMsg;
  nid.hIcon = ::LoadIconW(::GetModuleHandleW(nullptr),
                          MAKEINTRESOURCEW(IDI_APP_ICON));
  nid.hBalloonIcon = nid.hIcon;
  nid.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON;
  CopyWideTruncated(nid.szTip, sizeof(nid.szTip) / sizeof(nid.szTip[0]),
                    L"Meerai");
  CopyWideTruncated(nid.szInfoTitle,
                    sizeof(nid.szInfoTitle) / sizeof(nid.szInfoTitle[0]),
                    Utf8ToWide(title));
  CopyWideTruncated(nid.szInfo, sizeof(nid.szInfo) / sizeof(nid.szInfo[0]),
                    Utf8ToWide(body));
  const DWORD action = notification_icon_added_ ? NIM_MODIFY : NIM_ADD;
  const BOOL ok = ::Shell_NotifyIconW(action, &nid);
  if (ok) {
    notification_icon_added_ = true;
    last_notification_id_ = id;
    return true;
  }
  return false;
}

void FlutterWindow::ClearNotificationIcon() {
  if (!notification_icon_added_) return;
  HWND hwnd = GetHandle();
  if (hwnd) {
    NOTIFYICONDATAW nid = {};
    nid.cbSize = sizeof(nid);
    nid.hWnd = hwnd;
    nid.uID = kMeeraiNotificationIconId;
    ::Shell_NotifyIconW(NIM_DELETE, &nid);
  }
  notification_icon_added_ = false;
  last_notification_id_.clear();
}
