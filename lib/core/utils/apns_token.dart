import 'dart:async';

import 'package:fl_lib/fl_lib.dart';
import 'package:plain_notification_token/plain_notification_token.dart';

/// How long to wait for APNs to hand over a token after permission is granted.
const _apnsTokenTimeout = Duration(seconds: 8);

/// This device's APNs token, asking for notification permission first.
///
/// iOS delivers the token asynchronously after permission is granted, and can
/// have delivered it before this call starts. So this listens for both the
/// permission answer and token refreshes before requesting permission, checks
/// the token already handed to the plugin, and only then waits for a new one.
Future<String?> requestApnsPushToken() async {
  if (!isIOS) return null;
  final instance = ApnsToken();

  final settings = Completer<IosNotificationSettings>();
  final token = Completer<String?>();
  final settingsSub = instance.onIosSettingsRegistered.listen((value) {
    if (!settings.isCompleted) settings.complete(value);
  });
  final tokenSub = instance.onTokenRefresh.listen((value) {
    if (value.isNotEmpty && !token.isCompleted) token.complete(value);
  });

  try {
    await instance.requestPermission();
    final answer = await settings.future;
    if (!answer.alert && !answer.badge && !answer.sound) return null;

    final ready = await instance.getToken();
    if (ready != null && ready.isNotEmpty) return ready;

    return await token.future.timeout(
      _apnsTokenTimeout,
      onTimeout: () => null,
    );
  } finally {
    await settingsSub.cancel();
    await tokenSub.cancel();
  }
}
