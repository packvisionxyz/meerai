#include "my_application.h"

#include <flutter_linux/flutter_linux.h>

#include "flutter/generated_plugin_registrant.h"

struct _MyApplication {
  GtkApplication parent_instance;
  char** dart_entrypoint_arguments;
  FlMethodChannel* file_drop_channel;
  FlMethodChannel* file_ops_channel;
  FlMethodChannel* notifications_channel;
  gint64 file_clipboard_seq;
  gboolean file_drag_active;
  gint last_drag_x;
  gint last_drag_y;
};

struct FileClipboardData {
  gchar* gnome_payload;
  gchar* uri_list;
  gchar* code_file_list;
};

static void file_clipboard_data_free(gpointer user_data) {
  auto* data = static_cast<FileClipboardData*>(user_data);
  if (data == nullptr) return;
  g_free(data->gnome_payload);
  g_free(data->uri_list);
  g_free(data->code_file_list);
  g_free(data);
}

static void file_clipboard_get_cb(GtkClipboard* clipboard,
                                  GtkSelectionData* selection_data, guint info,
                                  gpointer user_data) {
  auto* data = static_cast<FileClipboardData*>(user_data);
  if (data == nullptr) return;
  const gchar* payload = nullptr;
  if (info == 0) {
    payload = data->gnome_payload;
  } else if (info == 1) {
    payload = data->uri_list;
  } else if (info == 2) {
    payload = data->code_file_list;
  }
  if (payload == nullptr) return;
  GdkAtom target = gtk_selection_data_get_target(selection_data);
  gtk_selection_data_set(selection_data, target, 8,
                         reinterpret_cast<const guchar*>(payload),
                         static_cast<gint>(strlen(payload)));
}

static void file_clipboard_clear_cb(GtkClipboard* clipboard,
                                    gpointer user_data) {
  file_clipboard_data_free(user_data);
}

static void append_unique_uri_path(FlValue* paths, GHashTable* seen,
                                   const gchar* raw_uri) {
  if (raw_uri == nullptr || raw_uri[0] == '\0') return;
  g_autofree gchar* filename = g_filename_from_uri(raw_uri, nullptr, nullptr);
  if (filename == nullptr || filename[0] == '\0') return;
  if (g_hash_table_contains(seen, filename)) return;
  g_hash_table_add(seen, g_strdup(filename));
  fl_value_append_take(paths, fl_value_new_string(filename));
}

static void handle_file_ops_method_call(FlMethodChannel* channel,
                                        FlMethodCall* method_call,
                                        gpointer user_data) {
  MyApplication* self = MY_APPLICATION(user_data);
  const gchar* method = fl_method_call_get_name(method_call);
  FlValue* args = fl_method_call_get_args(method_call);

  if (g_strcmp0(method, "writeFileClipboard") == 0) {
    gboolean is_cut = FALSE;
    GString* gnome_buf = g_string_new("copy");
    GString* uri_buf = g_string_new("");
    GString* code_buf = g_string_new("");
    gboolean has_items = FALSE;
    if (args != nullptr && fl_value_get_type(args) == FL_VALUE_TYPE_MAP) {
      FlValue* op_val = fl_value_lookup_string(args, "operation");
      if (op_val != nullptr && fl_value_get_type(op_val) == FL_VALUE_TYPE_STRING &&
          g_strcmp0(fl_value_get_string(op_val), "cut") == 0) {
        is_cut = TRUE;
        g_string_assign(gnome_buf, "cut");
      }
      FlValue* paths_val = fl_value_lookup_string(args, "paths");
      if (paths_val != nullptr &&
          fl_value_get_type(paths_val) == FL_VALUE_TYPE_LIST) {
        size_t len = fl_value_get_length(paths_val);
        for (size_t i = 0; i < len; ++i) {
          FlValue* item = fl_value_get_list_value(paths_val, i);
          if (item == nullptr ||
              fl_value_get_type(item) != FL_VALUE_TYPE_STRING) {
            continue;
          }
          const gchar* path = fl_value_get_string(item);
          if (path == nullptr || path[0] == '\0') continue;
          g_autofree gchar* uri = g_filename_to_uri(path, nullptr, nullptr);
          if (uri == nullptr) continue;
          g_string_append_c(gnome_buf, '\n');
          g_string_append(gnome_buf, uri);
          g_string_append(uri_buf, uri);
          g_string_append(uri_buf, "\r\n");
          if (has_items) g_string_append_c(code_buf, '\n');
          g_string_append(code_buf, uri);
          has_items = TRUE;
        }
      }
    }
    (void)is_cut;
    gboolean ok = FALSE;
    if (has_items) {
      auto* data = g_new0(FileClipboardData, 1);
      data->gnome_payload = g_string_free(gnome_buf, FALSE);
      data->uri_list = g_string_free(uri_buf, FALSE);
      data->code_file_list = g_string_free(code_buf, FALSE);
      static const GtkTargetEntry targets[] = {
          {const_cast<gchar*>("x-special/gnome-copied-files"), 0, 0},
          {const_cast<gchar*>("text/uri-list"), 0, 1},
          {const_cast<gchar*>("code/file-list"), 0, 2},
      };
      GtkClipboard* clipboard = gtk_clipboard_get(GDK_SELECTION_CLIPBOARD);
      ok = gtk_clipboard_set_with_data(clipboard, targets, 3,
                                       file_clipboard_get_cb,
                                       file_clipboard_clear_cb, data);
      if (ok) {
        gtk_clipboard_set_can_store(clipboard, targets, 3);
        self->file_clipboard_seq++;
      } else {
        file_clipboard_data_free(data);
      }
    } else {
      g_string_free(gnome_buf, TRUE);
      g_string_free(uri_buf, TRUE);
      g_string_free(code_buf, TRUE);
    }
    g_autoptr(FlValue) res = fl_value_new_map();
    fl_value_set_string_take(res, "ok", fl_value_new_bool(ok));
    fl_value_set_string_take(res, "changeCount",
                             fl_value_new_int(self->file_clipboard_seq));
    fl_method_call_respond_success(method_call, res, nullptr);
    return;
  }

  if (g_strcmp0(method, "readFileClipboard") == 0) {
    GtkClipboard* clipboard = gtk_clipboard_get(GDK_SELECTION_CLIPBOARD);
    g_autoptr(FlValue) paths = fl_value_new_list();
    g_autoptr(GHashTable) seen =
        g_hash_table_new_full(g_str_hash, g_str_equal, g_free, nullptr);
    const gchar* operation = "copy";

    GdkAtom gnome_atom =
        gdk_atom_intern_static_string("x-special/gnome-copied-files");
    GtkSelectionData* gnome_data =
        gtk_clipboard_wait_for_contents(clipboard, gnome_atom);
    if (gnome_data != nullptr && gtk_selection_data_get_length(gnome_data) > 0) {
      const guchar* raw = gtk_selection_data_get_data(gnome_data);
      gint len = gtk_selection_data_get_length(gnome_data);
      g_autofree gchar* text =
          g_strndup(reinterpret_cast<const gchar*>(raw), static_cast<gsize>(len));
      g_auto(GStrv) lines = g_strsplit(text, "\n", -1);
      if (lines != nullptr && lines[0] != nullptr) {
        g_strstrip(lines[0]);
        if (g_strcmp0(lines[0], "cut") == 0) operation = "cut";
        for (int i = 1; lines[i] != nullptr; ++i) {
          g_strstrip(lines[i]);
          append_unique_uri_path(paths, seen, lines[i]);
        }
      }
      gtk_selection_data_free(gnome_data);
    }

    if (fl_value_get_length(paths) == 0) {
      GdkAtom code_atom = gdk_atom_intern_static_string("code/file-list");
      GtkSelectionData* code_data =
          gtk_clipboard_wait_for_contents(clipboard, code_atom);
      if (code_data != nullptr &&
          gtk_selection_data_get_length(code_data) > 0) {
        const guchar* raw = gtk_selection_data_get_data(code_data);
        gint len = gtk_selection_data_get_length(code_data);
        g_autofree gchar* text = g_strndup(
            reinterpret_cast<const gchar*>(raw), static_cast<gsize>(len));
        g_auto(GStrv) lines = g_strsplit(text, "\n", -1);
        for (int i = 0; lines != nullptr && lines[i] != nullptr; ++i) {
          g_strstrip(lines[i]);
          append_unique_uri_path(paths, seen, lines[i]);
        }
        gtk_selection_data_free(code_data);
      }
    }

    if (fl_value_get_length(paths) == 0) {
      gchar** uris = gtk_clipboard_wait_for_uris(clipboard);
      if (uris != nullptr) {
        for (int i = 0; uris[i] != nullptr; ++i) {
          append_unique_uri_path(paths, seen, uris[i]);
        }
        g_strfreev(uris);
      }
    }

    g_autoptr(FlValue) res = fl_value_new_map();
    fl_value_set_string(res, "paths", paths);
    fl_value_set_string_take(res, "operation", fl_value_new_string(operation));
    fl_value_set_string_take(res, "changeCount",
                             fl_value_new_int(self->file_clipboard_seq));
    fl_method_call_respond_success(method_call, res, nullptr);
    return;
  }

  if (g_strcmp0(method, "clearFileClipboardIfUnchanged") == 0) {
    gboolean cleared = FALSE;
    if (args != nullptr && fl_value_get_type(args) == FL_VALUE_TYPE_MAP) {
      FlValue* count_val = fl_value_lookup_string(args, "changeCount");
      if (count_val != nullptr &&
          fl_value_get_type(count_val) == FL_VALUE_TYPE_INT &&
          fl_value_get_int(count_val) == self->file_clipboard_seq) {
        gtk_clipboard_clear(gtk_clipboard_get(GDK_SELECTION_CLIPBOARD));
        cleared = TRUE;
      }
    }
    g_autoptr(FlValue) res = fl_value_new_bool(cleared);
    fl_method_call_respond_success(method_call, res, nullptr);
    return;
  }

  if (g_strcmp0(method, "revealInFileManager") == 0) {
    gboolean ok = FALSE;
    if (args != nullptr && fl_value_get_type(args) == FL_VALUE_TYPE_MAP) {
      FlValue* path_val = fl_value_lookup_string(args, "path");
      if (path_val != nullptr &&
          fl_value_get_type(path_val) == FL_VALUE_TYPE_STRING) {
        const gchar* path = fl_value_get_string(path_val);
        if (path != nullptr && path[0] != '\0') {
          g_autofree gchar* target = g_file_test(path, G_FILE_TEST_IS_DIR)
                                         ? g_strdup(path)
                                         : g_path_get_dirname(path);
          g_autofree gchar* uri = g_filename_to_uri(target, nullptr, nullptr);
          if (uri != nullptr) {
            ok = g_app_info_launch_default_for_uri(uri, nullptr, nullptr);
          }
        }
      }
    }
    g_autoptr(FlValue) res = fl_value_new_bool(ok);
    fl_method_call_respond_success(method_call, res, nullptr);
    return;
  }

  if (g_strcmp0(method, "moveToTrash") == 0) {
    gboolean ok = FALSE;
    if (args != nullptr && fl_value_get_type(args) == FL_VALUE_TYPE_MAP) {
      FlValue* path_val = fl_value_lookup_string(args, "path");
      if (path_val != nullptr &&
          fl_value_get_type(path_val) == FL_VALUE_TYPE_STRING) {
        const gchar* path = fl_value_get_string(path_val);
        if (path != nullptr && path[0] != '\0') {
          g_autoptr(GFile) file = g_file_new_for_path(path);
          ok = g_file_trash(file, nullptr, nullptr);
        }
      }
    }
    g_autoptr(FlValue) res = fl_value_new_bool(ok);
    fl_method_call_respond_success(method_call, res, nullptr);
    return;
  }

  fl_method_call_respond_not_implemented(method_call, nullptr);
}

static void on_open_notification_action(GSimpleAction* action,
                                        GVariant* parameter,
                                        gpointer user_data) {
  (void)action;
  MyApplication* self = MY_APPLICATION(user_data);
  GList* windows = gtk_application_get_windows(GTK_APPLICATION(self));
  if (windows != nullptr) {
    GtkWindow* existing = GTK_WINDOW(windows->data);
    gtk_widget_show(GTK_WIDGET(existing));
    gtk_window_deiconify(existing);
    gtk_window_present(existing);
  }
  const gchar* id =
      (parameter != nullptr && g_variant_is_of_type(parameter, G_VARIANT_TYPE_STRING))
          ? g_variant_get_string(parameter, nullptr)
          : "";
  if (self->notifications_channel != nullptr) {
    g_autoptr(FlValue) payload = fl_value_new_string(id);
    fl_method_channel_invoke_method(self->notifications_channel,
                                    "notificationClicked", payload, nullptr,
                                    nullptr, nullptr);
  }
}

static void handle_notifications_method_call(FlMethodChannel* channel,
                                             FlMethodCall* method_call,
                                             gpointer user_data) {
  (void)channel;
  MyApplication* self = MY_APPLICATION(user_data);
  const gchar* method = fl_method_call_get_name(method_call);
  if (g_strcmp0(method, "show") != 0) {
    fl_method_call_respond_not_implemented(method_call, nullptr);
    return;
  }
  FlValue* args = fl_method_call_get_args(method_call);
  const gchar* title = "";
  const gchar* body = "";
  const gchar* id = "meerai-notification";
  if (args != nullptr && fl_value_get_type(args) == FL_VALUE_TYPE_MAP) {
    FlValue* title_val = fl_value_lookup_string(args, "title");
    if (title_val != nullptr &&
        fl_value_get_type(title_val) == FL_VALUE_TYPE_STRING) {
      title = fl_value_get_string(title_val);
    }
    FlValue* body_val = fl_value_lookup_string(args, "body");
    if (body_val != nullptr &&
        fl_value_get_type(body_val) == FL_VALUE_TYPE_STRING) {
      body = fl_value_get_string(body_val);
    }
    FlValue* id_val = fl_value_lookup_string(args, "id");
    if (id_val != nullptr &&
        fl_value_get_type(id_val) == FL_VALUE_TYPE_STRING) {
      const gchar* raw_id = fl_value_get_string(id_val);
      if (raw_id != nullptr && raw_id[0] != '\0') {
        id = raw_id;
      }
    }
  }
  if (title == nullptr || title[0] == '\0') {
    g_autoptr(FlValue) res = fl_value_new_bool(FALSE);
    fl_method_call_respond_success(method_call, res, nullptr);
    return;
  }
  g_autoptr(GNotification) notification = g_notification_new(title);
  if (body != nullptr && body[0] != '\0') {
    g_notification_set_body(notification, body);
  }
  g_notification_set_default_action_and_target(
      notification, "app.open-notification", "s", id);
  g_application_send_notification(G_APPLICATION(self), id, notification);
  g_autoptr(FlValue) res = fl_value_new_bool(TRUE);
  fl_method_call_respond_success(method_call, res, nullptr);
}

static gboolean on_drag_motion(GtkWidget* widget, GdkDragContext* context,
                               gint x, gint y, guint time, gpointer user_data) {
  MyApplication* self = MY_APPLICATION(user_data);
  self->last_drag_x = x;
  self->last_drag_y = y;
  gdk_drag_status(context, GDK_ACTION_COPY, time);
  if (self->file_drop_channel != nullptr) {
    const gchar* method = self->file_drag_active ? "dragUpdated" : "dragEntered";
    self->file_drag_active = TRUE;
    g_autoptr(FlValue) payload = fl_value_new_map();
    fl_value_set_string_take(payload, "x", fl_value_new_float(static_cast<double>(x)));
    fl_value_set_string_take(payload, "y", fl_value_new_float(static_cast<double>(y)));
    fl_value_set_string_take(payload, "count", fl_value_new_int(0));
    fl_value_set_string_take(payload, "hasDirectory", fl_value_new_bool(FALSE));
    fl_method_channel_invoke_method(self->file_drop_channel, method, payload,
                                    nullptr, nullptr, nullptr);
  }
  return TRUE;
}

static void on_drag_leave(GtkWidget* widget, GdkDragContext* context,
                          guint time, gpointer user_data) {
  MyApplication* self = MY_APPLICATION(user_data);
  self->file_drag_active = FALSE;
  if (self->file_drop_channel != nullptr) {
    fl_method_channel_invoke_method(self->file_drop_channel, "dragExited",
                                    nullptr, nullptr, nullptr, nullptr);
  }
}

static gboolean on_drag_drop(GtkWidget* widget, GdkDragContext* context,
                             gint x, gint y, guint time, gpointer user_data) {
  MyApplication* self = MY_APPLICATION(user_data);
  self->last_drag_x = x;
  self->last_drag_y = y;
  GdkAtom target = gdk_atom_intern_static_string("text/uri-list");
  gtk_drag_get_data(widget, context, target, time);
  return TRUE;
}

static void on_drag_data_received(GtkWidget* widget, GdkDragContext* context,
                                  gint x, gint y, GtkSelectionData* data,
                                  guint info, guint time, gpointer user_data) {
  MyApplication* self = MY_APPLICATION(user_data);
  self->file_drag_active = FALSE;
  gchar** uris = gtk_selection_data_get_uris(data);
  gboolean success = FALSE;
  if (uris != nullptr && self->file_drop_channel != nullptr) {
    g_autoptr(FlValue) paths = fl_value_new_list();
    for (int i = 0; uris[i] != nullptr; ++i) {
      gchar* filename = g_filename_from_uri(uris[i], nullptr, nullptr);
      if (filename != nullptr && filename[0] != '\0') {
        fl_value_append_take(paths, fl_value_new_string(filename));
        success = TRUE;
      }
      g_free(filename);
    }
    if (success) {
      g_autoptr(FlValue) payload = fl_value_new_map();
      fl_value_set_string(payload, "paths", paths);
      fl_value_set_string_take(payload, "x", fl_value_new_float(static_cast<double>(x)));
      fl_value_set_string_take(payload, "y", fl_value_new_float(static_cast<double>(y)));
      fl_method_channel_invoke_method(self->file_drop_channel, "filesDropped",
                                      payload, nullptr, nullptr, nullptr);
    } else {
      fl_method_channel_invoke_method(self->file_drop_channel, "dragExited",
                                      nullptr, nullptr, nullptr, nullptr);
    }
  }
  g_strfreev(uris);
  gtk_drag_finish(context, success, FALSE, time);
}

G_DEFINE_TYPE(MyApplication, my_application, GTK_TYPE_APPLICATION)

// Called when first Flutter frame received.
static void first_frame_cb(MyApplication* self, FlView* view) {
  gtk_widget_show(gtk_widget_get_toplevel(GTK_WIDGET(view)));
}

// Implements GApplication::activate.
static void my_application_activate(GApplication* application) {
  MyApplication* self = MY_APPLICATION(application);

  GList* windows = gtk_application_get_windows(GTK_APPLICATION(application));
  if (windows != nullptr) {
    GtkWindow* existing = GTK_WINDOW(windows->data);
    gtk_widget_show(GTK_WIDGET(existing));
    gtk_window_deiconify(existing);
    gtk_window_present(existing);
    return;
  }

  GtkWindow* window =
      GTK_WINDOW(gtk_application_window_new(GTK_APPLICATION(application)));
  gtk_window_set_default_size(window, 1280, 720);

  // If you want to use a header bar, uncomment the following lines.
  // Header bars are commonly used in GNOME based desktop environments and
  // allow additional widgets to be added to the title bar.
  // See https://docs.gtk.org/gtk3/class.HeaderBar.html
  // GtkHeaderBar* header_bar = GTK_HEADER_BAR(gtk_header_bar_new());
  // gtk_widget_show(GTK_WIDGET(header_bar));
  // gtk_header_bar_set_show_close_button(header_bar, TRUE);
  // gtk_window_set_titlebar(window, GTK_WIDGET(header_bar));

  gtk_window_set_title(window, "Meerai");

  g_autoptr(FlDartProject) project = fl_dart_project_new();
  fl_dart_project_set_dart_entrypoint_arguments(
      project, self->dart_entrypoint_arguments);

  FlView* view = fl_view_new(project);
  GdkRGBA background_color;
  // Background defaults to black, override it here if necessary, e.g. #00000000
  // for transparent.
  gdk_rgba_parse(&background_color, "#000000");
  fl_view_set_background_color(view, &background_color);
  gtk_widget_show(GTK_WIDGET(view));
  gtk_container_add(GTK_CONTAINER(window), GTK_WIDGET(view));

  // Show the window when Flutter renders.
  // Requires the view to be realized so we can start rendering.
  g_signal_connect_swapped(view, "first-frame", G_CALLBACK(first_frame_cb),
                           self);
  gtk_widget_realize(GTK_WIDGET(view));

  fl_register_plugins(FL_PLUGIN_REGISTRY(view));

  FlEngine* engine = fl_view_get_engine(view);
  g_autoptr(FlStandardMethodCodec) codec = fl_standard_method_codec_new();
  g_clear_object(&self->file_ops_channel);
  g_clear_object(&self->file_drop_channel);
  g_clear_object(&self->notifications_channel);
  self->file_drop_channel = fl_method_channel_new(
      fl_engine_get_binary_messenger(engine), "meerai/file_drop",
      FL_METHOD_CODEC(codec));
  self->file_ops_channel = fl_method_channel_new(
      fl_engine_get_binary_messenger(engine), "meerai/file_ops",
      FL_METHOD_CODEC(codec));
  self->file_clipboard_seq = 0;
  fl_method_channel_set_method_call_handler(
      self->file_ops_channel, handle_file_ops_method_call, self, nullptr);
  self->notifications_channel = fl_method_channel_new(
      fl_engine_get_binary_messenger(engine), "meerai/notifications",
      FL_METHOD_CODEC(codec));
  fl_method_channel_set_method_call_handler(
      self->notifications_channel, handle_notifications_method_call, self,
      nullptr);
  self->file_drag_active = FALSE;

  static const GtkTargetEntry drop_targets[] = {
      {const_cast<gchar*>("text/uri-list"), 0, 0},
  };
  gtk_drag_dest_set(GTK_WIDGET(view), GTK_DEST_DEFAULT_MOTION, drop_targets, 1,
                    GDK_ACTION_COPY);
  g_signal_connect(view, "drag-motion", G_CALLBACK(on_drag_motion), self);
  g_signal_connect(view, "drag-leave", G_CALLBACK(on_drag_leave), self);
  g_signal_connect(view, "drag-drop", G_CALLBACK(on_drag_drop), self);
  g_signal_connect(view, "drag-data-received",
                   G_CALLBACK(on_drag_data_received), self);

  gtk_widget_grab_focus(GTK_WIDGET(view));
}

// Implements GApplication::local_command_line.
static gboolean my_application_local_command_line(GApplication* application,
                                                  gchar*** arguments,
                                                  int* exit_status) {
  MyApplication* self = MY_APPLICATION(application);
  // Strip out the first argument as it is the binary name.
  self->dart_entrypoint_arguments = g_strdupv(*arguments + 1);

  g_autoptr(GError) error = nullptr;
  if (!g_application_register(application, nullptr, &error)) {
    g_warning("Failed to register: %s", error->message);
    *exit_status = 1;
    return TRUE;
  }

  g_application_activate(application);
  *exit_status = 0;

  return TRUE;
}

// Implements GApplication::startup.
static void my_application_startup(GApplication* application) {
  MyApplication* self = MY_APPLICATION(application);
  g_autoptr(GSimpleAction) open_action =
      g_simple_action_new("open-notification", G_VARIANT_TYPE_STRING);
  g_signal_connect(open_action, "activate",
                   G_CALLBACK(on_open_notification_action), self);
  g_action_map_add_action(G_ACTION_MAP(application), G_ACTION(open_action));

  G_APPLICATION_CLASS(my_application_parent_class)->startup(application);
}

// Implements GApplication::shutdown.
static void my_application_shutdown(GApplication* application) {
  // MyApplication* self = MY_APPLICATION(object);

  // Perform any actions required at application shutdown.

  G_APPLICATION_CLASS(my_application_parent_class)->shutdown(application);
}

// Implements GObject::dispose.
static void my_application_dispose(GObject* object) {
  MyApplication* self = MY_APPLICATION(object);
  g_clear_object(&self->notifications_channel);
  g_clear_object(&self->file_ops_channel);
  g_clear_object(&self->file_drop_channel);
  g_clear_pointer(&self->dart_entrypoint_arguments, g_strfreev);
  G_OBJECT_CLASS(my_application_parent_class)->dispose(object);
}

static void my_application_class_init(MyApplicationClass* klass) {
  G_APPLICATION_CLASS(klass)->activate = my_application_activate;
  G_APPLICATION_CLASS(klass)->local_command_line =
      my_application_local_command_line;
  G_APPLICATION_CLASS(klass)->startup = my_application_startup;
  G_APPLICATION_CLASS(klass)->shutdown = my_application_shutdown;
  G_OBJECT_CLASS(klass)->dispose = my_application_dispose;
}

static void my_application_init(MyApplication* self) {}

MyApplication* my_application_new() {
  // Set the program name to the application ID, which helps various systems
  // like GTK and desktop environments map this running application to its
  // corresponding .desktop file. This ensures better integration by allowing
  // the application to be recognized beyond its binary name.
  g_set_prgname(APPLICATION_ID);

  return MY_APPLICATION(g_object_new(
      my_application_get_type(), "application-id", APPLICATION_ID, "flags",
#if GLIB_CHECK_VERSION(2, 74, 0)
      G_APPLICATION_DEFAULT_FLAGS,
#else
      G_APPLICATION_FLAGS_NONE,
#endif
      nullptr));
}
