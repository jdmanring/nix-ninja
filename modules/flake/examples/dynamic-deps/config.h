#ifndef CONFIG_H
#define CONFIG_H

#define EXAMPLE_NAME "dynamic-deps example"

/* A string macro naming a host file, as c-ares' ares_private.h carries
 * PATH_HOSTS. The include scanner reads string macro bodies, so this reaches
 * the dynamic task's discovery as an absolute include outside the tree; it
 * must be dropped there, not carried as a climb past the root. */
#define PATH_HOSTS "/etc/hosts"

#endif