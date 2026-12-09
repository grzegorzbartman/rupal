<?php

/**
 * @file
 * Golden data for the user password reset mail: the mail that
 * NotificationHandler::sendPasswordReset() sends for user 1, captured with
 * the test mail collector. Changes `system.mail` and the state value only
 * for the run and restores both (also on error).
 *
 *   docker cp password_reset_mail.php ddev-rupal-ref-web:/tmp/tok-reset.php
 *   docker exec -u $(id -u dev) -w /var/www/html ddev-rupal-ref-web \
 *     vendor/bin/drush --uri=http://rupal-ref.ddev.site php:script /tmp/tok-reset.php > password_reset_mail.json
 */

use Drupal\user\Entity\User;
use Drupal\user\NotificationHandler;
use Drupal\user\OneTimeAuthentication;

$config = \Drupal::configFactory()->getEditable('system.mail');
$original = $config->get('interface');
$state = \Drupal::state();
$had_state = $state->get('system.test_mail_collector', NULL) !== NULL;
$out = [];
try {
  $config->set('interface', ['default' => 'test_mail_collector'] + $original)->save();
  $account = User::load(1);
  $sent = \Drupal::service(NotificationHandler::class)->sendPasswordReset($account);
  $mails = $state->get('system.test_mail_collector', []);
  $mail = end($mails);
  $time = \Drupal::time()->getRequestTime();
  $auth = \Drupal::service(OneTimeAuthentication::class);
  $hmac = $auth->generateHmac($account, $time);
  $out = [
    'sent' => $sent,
    'request_time' => $time,
    'hmac' => $hmac,
    'verify' => $auth->verifyHmac($account, $time, $hmac, 86400),
    'mail' => [
      'id' => $mail['id'],
      'module' => $mail['module'],
      'key' => $mail['key'],
      'to' => $mail['to'],
      'from' => $mail['from'],
      'reply-to' => $mail['reply-to'],
      'langcode' => $mail['langcode'],
      'send' => $mail['send'],
      'subject' => $mail['subject'],
      'body' => $mail['body'],
      'headers' => $mail['headers'],
    ],
  ];
}
finally {
  $config->set('interface', $original)->save();
  if (!$had_state) {
    $state->delete('system.test_mail_collector');
  }
}
echo json_encode($out, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
