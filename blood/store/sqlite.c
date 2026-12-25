/* The few SQLite calls the store needs, with lengths instead of terminated strings. Connections and
 * statements cross the boundary as numbers that only this file turns back into pointers. */
#include <limits.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>
#include <sqlite3.h>

static sqlite3 *connection(uint64_t handle) { return (sqlite3 *)(uintptr_t)handle; }
static sqlite3_stmt *statement(uint64_t handle) { return (sqlite3_stmt *)(uintptr_t)handle; }

/* Opens the file named by the `length` bytes of `path`, creating it if needed. */
int32_t docket_sql_open(const uint8_t *path, size_t length, uint64_t *out) {
    char *name = sqlite3_malloc64(length + 1);
    if (!name) return SQLITE_NOMEM;
    memcpy(name, path, length);
    name[length] = 0;
    sqlite3 *opened = NULL;
    int result = strlen(name) == length
        ? sqlite3_open_v2(name, &opened, SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE | SQLITE_OPEN_NOMUTEX, NULL)
        : SQLITE_CANTOPEN;
    sqlite3_free(name);
    if (result != SQLITE_OK) {
        sqlite3_close(opened);
        opened = NULL;
    } else {
        sqlite3_busy_timeout(opened, 250);
    }
    *out = (uint64_t)(uintptr_t)opened;
    return result;
}

void docket_sql_close(uint64_t handle) { sqlite3_close_v2(connection(handle)); }

/* Compiles the first statement of `text`. `rest` gets the offset after it. A text without a statement
 * gives the handle 0. */
int32_t docket_sql_prepare(uint64_t handle, const uint8_t *text, size_t length, uint64_t *out, uint64_t *rest) {
    sqlite3_stmt *compiled = NULL;
    const char *tail = (const char *)text;
    *out = 0;
    *rest = length;
    if (length == 0) return SQLITE_OK;
    if (length > INT_MAX) return SQLITE_TOOBIG;
    int result = sqlite3_prepare_v2(connection(handle), (const char *)text, (int)length, &compiled, &tail);
    *out = (uint64_t)(uintptr_t)compiled;
    if (result == SQLITE_OK) *rest = (uint64_t)(tail - (const char *)text);
    return result;
}

int32_t docket_sql_bind_text(uint64_t handle, int32_t index, const uint8_t *text, size_t length) {
    return sqlite3_bind_text64(statement(handle), index, length ? (const char *)text : "", length, SQLITE_TRANSIENT, SQLITE_UTF8);
}

int32_t docket_sql_bind_integer(uint64_t handle, int32_t index, int64_t value) {
    return sqlite3_bind_int64(statement(handle), index, value);
}

int32_t docket_sql_step(uint64_t handle) { return sqlite3_step(statement(handle)); }

int32_t docket_sql_column_count(uint64_t handle) { return sqlite3_column_count(statement(handle)); }

int32_t docket_sql_column_type(uint64_t handle, int32_t column) { return sqlite3_column_type(statement(handle), column); }

int64_t docket_sql_column_integer(uint64_t handle, int32_t column) { return sqlite3_column_int64(statement(handle), column); }

/* Copies as much of the text as fits, and returns its whole length. */
uint64_t docket_sql_column_text(uint64_t handle, int32_t column, uint8_t *out, size_t capacity) {
    const unsigned char *text = sqlite3_column_text(statement(handle), column);
    uint64_t length = (uint64_t)sqlite3_column_bytes(statement(handle), column);
    if (text && capacity) memcpy(out, text, length < capacity ? length : capacity);
    return length;
}

void docket_sql_finalize(uint64_t handle) { sqlite3_finalize(statement(handle)); }

int64_t docket_sql_changes(uint64_t handle) { return sqlite3_changes64(connection(handle)); }

/* Whether a transaction is open. */
int32_t docket_sql_in_transaction(uint64_t handle) { return !sqlite3_get_autocommit(connection(handle)); }
