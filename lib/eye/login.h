#include "colours.h"
#include <dirent.h>
#include <json-c/json.h>
#include <sys/socket.h>
#include <sys/un.h>

#define MANY 64
struct person {
    char name[64];
    int session;
};
struct desktop {
    char id[96], name[64], run[400], names[96];
    bool x11;
};
static struct person people[MANY];
static struct desktop desktops[MANY];
static int persons, desks, who, desk;
static const char *state_dir(void) {
    const char *d = getenv("AWM_LOGIN_STATE");
    return d ? d : "/var/lib/awm-login/state";
}

static void add_person(const char *name) {
    if (persons < MANY && *name && strlen(name) < sizeof people->name)
        snprintf(people[persons++].name, sizeof people->name, "%s", name);
}
static int by_name(const void *a, const void *b) { return strcasecmp(((const struct desktop *)a)->name, ((const struct desktop *)b)->name); }
static bool on_path(const char *program) {
    if (strchr(program, '/'))
        return !access(program, X_OK);
    char dirs[1024], full[1200];
    snprintf(dirs, sizeof dirs, "%s:/usr/local/bin:/usr/bin:/bin", getenv("PATH") ? getenv("PATH") : "");
    for (char *save, *d = strtok_r(dirs, ":", &save); d; d = strtok_r(NULL, ":", &save)) {
        snprintf(full, sizeof full, "%s/%s", d, program);
        if (!access(full, X_OK))
            return true;
    }
    return false;
}
static void read_desktop(const char *dir, const char *file, bool x11) {
    char path[1000], line[600];
    size_t n = strlen(file);
    if (desks == MANY || n < 9 || strcmp(file + n - 8, ".desktop") || n >= sizeof desktops->id)
        return;
    struct desktop d = {.x11 = x11};
    snprintf(d.id, sizeof d.id, "%s%s", x11 ? "x11/" : "", file);
    for (int k = 0; k < desks; k++)
        if (!strcmp(desktops[k].id, d.id))
            return;
    snprintf(path, sizeof path, "%s/%s", dir, file);
    FILE *f = fopen(path, "r");
    bool inside = false, skip = false;
    while (f && fgets(line, sizeof line, f)) {
        if (!strchr(line, '\n') && !feof(f))
            skip = true;
        line[strcspn(line, "\r\n")] = 0;
        if (*line == '[')
            inside = !strcmp(line, "[Desktop Entry]");
        char *v = strchr(line, '=');
        if (!inside || !v)
            continue;
        *v++ = 0;
        if (!strcmp(line, "Name"))
            snprintf(d.name, sizeof d.name, "%.50s", v);
        else if (!strcmp(line, "DesktopNames"))
            snprintf(d.names, sizeof d.names, "%s", v);
        else if (!strcmp(line, "TryExec"))
            skip |= !on_path(v);
        else if (!strcmp(line, "Hidden") || !strcmp(line, "NoDisplay"))
            skip |= !strcmp(v, "true");
        else if (!strcmp(line, "Exec")) {
            char *to = d.run, *end = d.run + sizeof d.run - 1;
            skip |= strlen(v) >= sizeof d.run;
            for (; *v && to < end; v++)
                if (*v == '%' && v[1])
                    v += v[1] == '%' ? (*to++ = '%', 1) : 1;
                else
                    *to++ = *v;
            *to = 0;
        }
    }
    if (f)
        fclose(f);
    if (skip || !*d.run || !*d.name)
        return;
    for (char *p = d.name; *p; p++)
        if ((unsigned char)*p < 32 || (unsigned char)*p > 126)
            *p = '?';
    if (x11 && strlen(d.name) < 44)
        strcat(d.name, " (X11)");
    for (char *p = d.names + strlen(d.names); p > d.names && p[-1] == ';';)
        *--p = 0;
    for (char *p = d.names; *p; p++)
        if (*p == ';')
            *p = ':';
    desktops[desks++] = d;
}
static void look_around(void) {
#ifdef LOCK_TEST_PASSWORD
    char list[200];
    snprintf(list, sizeof list, "%s", getenv("AWM_LOGIN_USERS") ? getenv("AWM_LOGIN_USERS") : "you");
    for (char *save, *n = strtok_r(list, ",", &save); n; n = strtok_r(NULL, ",", &save))
        add_person(n);
#else
    struct passwd *p;
    for (setpwent(); (p = getpwent());) {
        const char *leaf = p->pw_shell ? strrchr(p->pw_shell, '/') : NULL;
        if (p->pw_uid >= 1000 && p->pw_uid < 60000 && leaf && strcmp(leaf, "/nologin") && strcmp(leaf, "/false"))
            add_person(p->pw_name);
    }
    endpwent();
    if (!persons)
        add_person("root");
#endif
    char dirs[1024], dir[700];
    const char *data = getenv("XDG_DATA_DIRS");
    snprintf(dirs, sizeof dirs, "%s", data && *data ? data : "/usr/local/share:/usr/share");
    bool startx = on_path("startx");
    for (char *save, *d = strtok_r(dirs, ":", &save); d; d = strtok_r(NULL, ":", &save))
        for (int x = 0; x < 1 + startx; x++) {
            snprintf(dir, sizeof dir, "%s/%s", d, x ? "xsessions" : "wayland-sessions");
            DIR *all = opendir(dir);
            for (struct dirent *e; all && (e = readdir(all));)
                read_desktop(dir, e->d_name, x);
            if (all)
                closedir(all);
        }
    if (!desks)
        desktops[desks++] = (struct desktop){.id = "shell", .name = "Terminal", .run = "/bin/sh -l"};
    qsort(desktops, desks, sizeof *desktops, by_name);
    int first = 0;
    for (int k = 0; k < desks; k++)
        if (!strncmp(desktops[k].id, "asciiwm", 7))
            first = k;
    for (int k = 0; k < persons; k++)
        people[k].session = first;
    char path[300], line[300];
    snprintf(path, sizeof path, "%s/last", state_dir());
    FILE *f = fopen(path, "r");
    for (int n = 0; f && n < 4 * MANY && fgets(line, sizeof line, f); n++) {
        char name[64], id[96];
        if (sscanf(line, "%63s %95s", name, id) != 2)
            continue;
        for (int k = 0; k < persons; k++)
            if (!strcmp(people[k].name, name)) {
                if (!n)
                    who = k;
                for (int s = 0; s < desks; s++)
                    if (!strcmp(desktops[s].id, id))
                        people[k].session = s;
            }
    }
    if (f)
        fclose(f);
    desk = people[who].session;
}
static void remember(void) {
    char path[300], part[300];
    snprintf(path, sizeof path, "%s/last", state_dir());
    snprintf(part, sizeof part, "%s/last.new", state_dir());
    people[who].session = desk;
    FILE *f = fopen(part, "w");
    if (!f)
        return;
    fprintf(f, "%s %s\n", people[who].name, desktops[desk].id);
    for (int k = 0; k < persons; k++)
        if (k != who)
            fprintf(f, "%s %s\n", people[k].name, desktops[people[k].session].id);
    if (!fclose(f))
        rename(part, path);
}

static int listed[SCENES];
static int desktop_scene = -1, picked = -1;
static unsigned desktop_rgb;
static int by_title(const void *a, const void *b) { return strcmp(names[*(const int *)a], names[*(const int *)b]); }
static const char *this_turn(void) {
    const char *t = getenv("AWM_TURN");
    return t && *t ? t : "0";
}
static unsigned colour_of(int scene) {
    if (scene == desktop_scene)
        return desktop_rgb;
    for (int k = 0; colours[k].name; k++)
        if (!strcmp(colours[k].name, names[scene]))
            return colours[k].rgb;
    return 0xff8a7a;
}
static void read_pick(void) {
    char path[300], name[24], when[24];
    for (int k = 0; k < SCENES; k++)
        listed[k] = k;
    qsort(listed, SCENES, sizeof *listed, by_title);
    snprintf(path, sizeof path, "%s/scene", state_dir());
    FILE *f = fopen(path, "r");
    if (f && fscanf(f, "%23s %23s", name, when) == 2 && !strcmp(when, this_turn()))
        for (int k = 0; k < SCENES; k++)
            if (!strcmp(names[k], name))
                picked = k;
    if (f)
        fclose(f);
}
static void keep_pick(int scene) {
    char path[300], part[300];
    picked = scene;
    snprintf(path, sizeof path, "%s/scene", state_dir());
    if (scene < 0) {
        unlink(path);
        return;
    }
    snprintf(part, sizeof part, "%s/scene.new", state_dir());
    FILE *f = fopen(part, "w");
    if (!f)
        return;
    fprintf(f, "%s %s\n", names[scene], this_turn());
    if (!fclose(f))
        rename(part, path);
}

static bool all(int fd, void *data, size_t n, bool out);
static json_object *ask_greetd(int fd, json_object *what) {
    const char *text = json_object_to_json_string_ext(what, JSON_C_TO_STRING_PLAIN);
    uint32_t n = strlen(text);
    bool sent = all(fd, &n, sizeof n, true) && all(fd, (void *)text, n, true);
    explicit_bzero((void *)text, n);
    json_object_put(what);
    if (!sent || !all(fd, &n, sizeof n, false) || n > 1 << 16)
        return NULL;
    char *back = calloc(1, n + 1);
    json_object *got = back && all(fd, back, n, false) ? json_tokener_parse(back) : NULL;
    free(back);
    return got;
}
static const char *word(json_object *o, const char *key) {
    json_object *v;
    const char *s = json_object_object_get_ex(o, key, &v) ? json_object_get_string(v) : NULL;
    return s ? s : "";
}
static json_object *request(const char *type, const char *key, const char *value) {
    json_object *o = json_object_new_object();
    json_object_object_add(o, "type", json_object_new_string(type));
    if (key)
        json_object_object_add(o, key, json_object_new_string(value));
    return o;
}
static void quoted(char *to, size_t n, const char *from) {
    size_t k = 0;
    to[k++] = '\'';
    for (; *from && k + 6 < n; from++)
        if (*from == '\'')
            memcpy(to + k, "'\\''", 4), k += 4;
        else
            to[k++] = *from;
    to[k++] = '\'';
    to[k] = 0;
}
static bool sign_in(const char *user, const char *password, int session, void (*say)(const char *, int), int tell) {
    struct sockaddr_un at = {.sun_family = AF_UNIX};
    const char *path = getenv("GREETD_SOCK");
    int fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    if (!path || strlen(path) >= sizeof at.sun_path || fd < 0) {
        say("greetd is not running", tell);
        return false;
    }
    strcpy(at.sun_path, path);
    if (connect(fd, (struct sockaddr *)&at, sizeof at)) {
        say("greetd does not answer", tell);
        close(fd);
        return false;
    }
    json_object_put(ask_greetd(fd, request("cancel_session", NULL, NULL)));
    json_object *got = ask_greetd(fd, request("create_session", "username", user));
    bool given = false, good = false;
    for (int round = 0; got && round < 32; round++) {
        const char *type = word(got, "type");
        if (!strcmp(type, "success")) {
            good = true;
            break;
        }
        if (strcmp(type, "auth_message")) {
            if (strcmp(word(got, "error_type"), "auth_error"))
                say(word(got, "description"), tell);
            break;
        }
        const char *kind = word(got, "auth_message_type");
        json_object *next;
        if (!strcmp(kind, "secret") || !strcmp(kind, "visible")) {
            if (given) {
                say("This login asks for more than a password. Ctrl + Alt + F3 has a text login.", tell);
                break;
            }
            given = true;
            next = request("post_auth_message_response", "response", password);
        } else {
            say(word(got, "auth_message"), tell);
            next = request("post_auth_message_response", NULL, NULL);
        }
        json_object_put(got);
        got = ask_greetd(fd, next);
    }
    if (!got)
        say("greetd stopped answering", tell);
    json_object_put(got);
    if (good) {
        const struct desktop *d = &desktops[session];
        char text[1000], id[96];
        json_object *start = request("start_session", NULL, NULL), *run = json_object_new_array(), *env = json_object_new_array();
        json_object_array_add(run, json_object_new_string(AWM_LOGIN_RUN));
        json_object_array_add(run, json_object_new_string(d->x11 ? "x11" : "wayland"));
        quoted(text, sizeof text, d->run);
        json_object_array_add(run, json_object_new_string(text));
        json_object_object_add(start, "cmd", run);
        snprintf(id, sizeof id, "%s", d->x11 ? d->id + 4 : d->id);
        if (strstr(id, ".desktop"))
            *strstr(id, ".desktop") = 0;
        snprintf(text, sizeof text, "XDG_SESSION_TYPE=%s", d->x11 ? "x11" : "wayland");
        json_object_array_add(env, json_object_new_string(text));
        snprintf(text, sizeof text, "DESKTOP_SESSION=%s", id);
        json_object_array_add(env, json_object_new_string(text));
        snprintf(text, sizeof text, "XDG_SESSION_DESKTOP=%s", id);
        json_object_array_add(env, json_object_new_string(text));
        if (*d->names) {
            snprintf(text, sizeof text, "XDG_CURRENT_DESKTOP=%s", d->names);
            json_object_array_add(env, json_object_new_string(text));
        }
        json_object_object_add(start, "env", env);
        got = ask_greetd(fd, start);
        good = got && !strcmp(word(got, "type"), "success");
        if (!good)
            say(got ? word(got, "description") : "greetd stopped answering", tell);
        json_object_put(got);
    } else
        json_object_put(ask_greetd(fd, request("cancel_session", NULL, NULL)));
    close(fd);
    return good;
}

static const struct power {
    const char *text, *word;
} powers[] = {{"F1 Sleep", "suspend"}, {"F2 Restart", "reboot"}, {"F3 Shut down", "poweroff"}};
static int armed = -1;
static int64_t armed_until;
static void power(int k) {
    if (fork())
        return;
    for (int fd = 3; fd < 64; fd++)
        close(fd);
    sigset_t none;
    sigemptyset(&none);
    sigprocmask(SIG_SETMASK, &none, NULL);
#ifdef LOCK_TEST_PASSWORD
    fprintf(stderr, "power %s\n", powers[k].word);
#else
    execlp("systemctl", "systemctl", powers[k].word, NULL);
    execlp("loginctl", "loginctl", powers[k].word, NULL);
#endif
    _exit(1);
}
