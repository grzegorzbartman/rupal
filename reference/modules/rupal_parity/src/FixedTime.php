<?php

declare(strict_types=1);

namespace Drupal\rupal_parity;

use Drupal\Component\Datetime\TimeInterface;
use Drupal\Core\Site\Settings;

/**
 * Returns a fixed time when $settings['rupal_parity_clock'] is set.
 *
 * The parity harness needs the same timestamps in PHP Drupal and Rupal.
 */
final class FixedTime implements TimeInterface {

  public function __construct(private readonly TimeInterface $inner) {}

  private function fixed(): ?int {
    $value = Settings::get('rupal_parity_clock');
    return is_numeric($value) ? (int) $value : NULL;
  }

  public function getRequestTime(): int {
    return $this->fixed() ?? $this->inner->getRequestTime();
  }

  public function getRequestMicroTime(): float {
    $fixed = $this->fixed();
    return $fixed !== NULL ? (float) $fixed : $this->inner->getRequestMicroTime();
  }

  public function getCurrentTime(): int {
    return $this->fixed() ?? $this->inner->getCurrentTime();
  }

  public function getCurrentMicroTime(): float {
    $fixed = $this->fixed();
    return $fixed !== NULL ? (float) $fixed : $this->inner->getCurrentMicroTime();
  }

}
