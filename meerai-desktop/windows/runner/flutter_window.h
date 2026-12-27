#ifndef RUNNER_FLUTTER_WINDOW_H_
#define RUNNER_FLUTTER_WINDOW_H_

#include <flutter/dart_project.h>
#include <flutter/encodable_value.h>
#include <flutter/flutter_view_controller.h>
#include <flutter/method_channel.h>
#include <oleidl.h>

#include <memory>
#include <string>

#include "win32_window.h"

class FlutterWindow : public Win32Window {
 public:
  explicit FlutterWindow(const flutter::DartProject& project);
  virtual ~FlutterWindow();

 protected:
  bool OnCreate() override;
  void OnDestroy() override;
  LRESULT MessageHandler(HWND window, UINT const message, WPARAM const wparam,
                         LPARAM const lparam) noexcept override;

 private:
  bool ShowNativeNotification(const std::string& id, const std::string& title,
                              const std::string& body);
  void ClearNotificationIcon();

  flutter::DartProject project_;
  std::unique_ptr<flutter::FlutterViewController> flutter_controller_;
  std::unique_ptr<flutter::MethodChannel<flutter::EncodableValue>>
      file_drop_channel_;
  std::unique_ptr<flutter::MethodChannel<flutter::EncodableValue>>
      file_ops_channel_;
  std::unique_ptr<flutter::MethodChannel<flutter::EncodableValue>>
      notifications_channel_;
  bool notification_icon_added_ = false;
  std::string last_notification_id_;
  HWND drop_hwnd_ = nullptr;
  IDropTarget* drop_target_ = nullptr;
};

#endif
