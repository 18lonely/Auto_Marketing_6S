CREATE TABLE login_windows (
    known_account BOOLEAN NOT NULL,
    bucket BIGINT UNSIGNED NOT NULL,
    window_start DATETIME NOT NULL,
    attempts TINYINT UNSIGNED NOT NULL,
    PRIMARY KEY (known_account, bucket)
) ENGINE=InnoDB;
