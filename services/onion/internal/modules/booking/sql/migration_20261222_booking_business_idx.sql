-- Supporting indexes for booking. Reminders, resources and services had no index starting
-- with the business. The end time index lets the overlap check skip past appointments.
--
-- Safe to re-run: each index is added only when absent.

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'booking_appointments' AND INDEX_NAME = 'idx_booking_appts_business_end'
    ),
    'SELECT 1',
    'ALTER TABLE booking_appointments ADD INDEX idx_booking_appts_business_end (business_id, end_time)'
);
PREPARE booking_business_idx_step FROM @sql;
EXECUTE booking_business_idx_step;
DEALLOCATE PREPARE booking_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'booking_reminders' AND INDEX_NAME = 'idx_booking_reminders_business_scheduled'
    ),
    'SELECT 1',
    'ALTER TABLE booking_reminders ADD INDEX idx_booking_reminders_business_scheduled (business_id, scheduled_at)'
);
PREPARE booking_business_idx_step FROM @sql;
EXECUTE booking_business_idx_step;
DEALLOCATE PREPARE booking_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'booking_resources' AND INDEX_NAME = 'idx_booking_resources_business_name'
    ),
    'SELECT 1',
    'ALTER TABLE booking_resources ADD INDEX idx_booking_resources_business_name (business_id, name)'
);
PREPARE booking_business_idx_step FROM @sql;
EXECUTE booking_business_idx_step;
DEALLOCATE PREPARE booking_business_idx_step;

SET @sql := IF(
    EXISTS (
        SELECT 1 FROM INFORMATION_SCHEMA.STATISTICS
        WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'booking_services' AND INDEX_NAME = 'idx_booking_services_business_name'
    ),
    'SELECT 1',
    'ALTER TABLE booking_services ADD INDEX idx_booking_services_business_name (business_id, name)'
);
PREPARE booking_business_idx_step FROM @sql;
EXECUTE booking_business_idx_step;
DEALLOCATE PREPARE booking_business_idx_step;
