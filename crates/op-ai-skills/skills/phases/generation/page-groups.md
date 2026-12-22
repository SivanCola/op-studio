---
name: page-groups
description: Organize document pages into flat groups on request
phase: [generation]
trigger:
  keywords: [page groups, group pages, organize pages, 页面分组, 整理页面]
priority: 25
budget: 400
category: domain
---

When organizing pages, read list_pages and use IDs, not names. pageGroups contains
ordered pageIds; rootOrder counts a group (including an empty one) as one item.
create_page_group collects ungrouped pages in document order. Use move_pages for
existing groups; omit groupId to move to the root. The insertion index counts
entries after removing the selected pages. Use reorder_page_group for a whole group.
add_page and duplicate_page accept a destination groupId. rename_page_group keeps
the group ID. delete_page_group keeps the pages unless deletion is explicitly
requested: use deletePages=true and the current ordered confirmPageIds. Re-read
list_pages after changes. Page groups do not change canvas layout or navigation.
