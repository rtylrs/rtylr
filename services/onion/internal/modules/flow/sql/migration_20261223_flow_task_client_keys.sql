-- The New task form sends a key it generates once per submit. A create sent twice with the same
-- key (a double click, or a request the network or a proxy repeated) must return the first task
-- instead of adding a copy, so the key is stored with the task it made and is unique within its
-- business. Tasks made without a key have no row here.
--
-- The key lives in its own table rather than on flow_tasks: altering flow_tasks makes MySQL
-- rebuild it under a shared lock because of its FULLTEXT index, which blocks task writes.
--
-- Safe to re-run: the table is created only when absent.

CREATE TABLE IF NOT EXISTS `flow_task_client_keys` (
  `business_id` bigint NOT NULL,
  `client_key` varchar(64) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci NOT NULL,
  `task_id` bigint NOT NULL,
  `created_at` timestamp NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`business_id`, `client_key`),
  KEY `idx_flow_task_client_keys_task` (`task_id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
