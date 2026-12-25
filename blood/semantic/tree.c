/* Parses one file with tree-sitter and writes its syntax tree into the caller's array, flattened in
 * source order. No pointer to a tree ever leaves this file. */
#include <stddef.h>
#include <stdint.h>
#include <tree_sitter/api.h>

const TSLanguage *tree_sitter_rust(void);
const TSLanguage *tree_sitter_typescript(void);
const TSLanguage *tree_sitter_tsx(void);

/* The same layout as `RawNode` in tree.blood. */
typedef struct {
    uint32_t kind;
    uint32_t field;
    uint32_t start;
    uint32_t end;
    uint32_t start_row;
    uint32_t end_row;
    uint32_t parent;
    /* The index after the last node inside this one. */
    uint32_t subtree_end;
    /* 1: named. 2: something inside could not be parsed. */
    uint32_t flags;
} DocketNode;

static const TSLanguage *language(uint32_t which) {
    switch (which) {
    case 0: return tree_sitter_typescript();
    case 1: return tree_sitter_tsx();
    case 2: return tree_sitter_rust();
    default: return NULL;
    }
}

static uint64_t flatten(TSTree *tree, DocketNode *out, size_t capacity) {
    TSTreeCursor cursor = ts_tree_cursor_new(ts_tree_root_node(tree));
    uint64_t count = 0;
    uint32_t parent = UINT32_MAX;
    for (;;) {
        TSNode node = ts_tree_cursor_current_node(&cursor);
        uint64_t at = count++;
        if (at < capacity) {
            out[at] = (DocketNode){
                .kind = ts_node_symbol(node),
                .field = ts_tree_cursor_current_field_id(&cursor),
                .start = ts_node_start_byte(node),
                .end = ts_node_end_byte(node),
                .start_row = ts_node_start_point(node).row,
                .end_row = ts_node_end_point(node).row,
                .parent = parent,
                .flags = (ts_node_is_named(node) ? 1u : 0u) | (ts_node_has_error(node) ? 2u : 0u),
            };
        }
        if (ts_tree_cursor_goto_first_child(&cursor)) {
            parent = (uint32_t)at;
            continue;
        }
        /* Leave every node that ends here. */
        for (;;) {
            if (count <= capacity) out[at].subtree_end = (uint32_t)count;
            if (ts_tree_cursor_goto_next_sibling(&cursor)) break;
            if (!ts_tree_cursor_goto_parent(&cursor)) {
                ts_tree_cursor_delete(&cursor);
                return count;
            }
            if (count <= capacity) {
                at = out[at].parent;
                parent = out[at].parent;
            }
        }
    }
}

/* Returns the number of nodes, or 0 if the text can't be parsed. If it is more than `capacity`, the
 * array is incomplete and the caller has to ask again with a larger one. */
uint64_t docket_tree_parse(uint32_t which, const uint8_t *text, size_t length, DocketNode *out, size_t capacity) {
    const TSLanguage *grammar = language(which);
    if (!grammar || length > UINT32_MAX) return 0;
    TSParser *parser = ts_parser_new();
    uint64_t count = 0;
    if (ts_parser_set_language(parser, grammar)) {
        TSTree *tree = ts_parser_parse_string(parser, NULL, (const char *)text, (uint32_t)length);
        if (tree) {
            count = flatten(tree, out, capacity);
            ts_tree_delete(tree);
        }
    }
    ts_parser_delete(parser);
    return count;
}

uint32_t docket_tree_kind_count(uint32_t which) {
    const TSLanguage *grammar = language(which);
    return grammar ? ts_language_symbol_count(grammar) : 0;
}

uint32_t docket_tree_field_count(uint32_t which) {
    const TSLanguage *grammar = language(which);
    return grammar ? ts_language_field_count(grammar) : 0;
}

/* Copies a name, cut to `capacity`, and returns the copy's length. */
static uint64_t copy(const char *name, uint8_t *out, size_t capacity) {
    uint64_t length = 0;
    if (!name) return 0;
    for (; name[length] && length < capacity; length++) out[length] = (uint8_t)name[length];
    return length;
}

uint64_t docket_tree_kind_name(uint32_t which, uint32_t kind, uint8_t *out, size_t capacity) {
    const TSLanguage *grammar = language(which);
    return grammar ? copy(ts_language_symbol_name(grammar, (TSSymbol)kind), out, capacity) : 0;
}

uint64_t docket_tree_field_name(uint32_t which, uint32_t field, uint8_t *out, size_t capacity) {
    const TSLanguage *grammar = language(which);
    return grammar ? copy(ts_language_field_name_for_id(grammar, (TSFieldId)field), out, capacity) : 0;
}
