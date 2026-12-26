import 'package:fl_lib/fl_lib.dart';
import 'package:plain_notification_token/plain_notification_token.dart';

/// This device's APNs token, asking for notification permission first:
/// iOS issues no token without it.
///
/// [onIosSettingsRegistered] is listened to before requesting permission
/// because the answer can arrive before the request itself resolves.
Future<String?> requestApnsPushToken() async {
  if (!isIOS) return null;
  final instance = ApnsToken();
  final registered = instance.onIosSettingsRegistered.first;
  await instance.requestPermission();
  await registered;
  return instance.getToken();
}
