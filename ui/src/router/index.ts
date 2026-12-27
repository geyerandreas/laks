import { createRouter, createWebHistory } from 'vue-router';
import { refreshAuthStatus } from '@/composables/useAuth';

const router = createRouter({
  history: createWebHistory(import.meta.env.BASE_URL),
  scrollBehavior() {
    // always scroll to top on navigation
    return { top: 0 };
  },
  routes: [
    { path: '/', component: () => import('@/pages/OverviewPage.vue') },
    { path: '/dashboard', redirect: '/' },
    {
      path: '/login',
      component: () => import('@/pages/LoginPage.vue'),
      meta: { public: true },
    },
    {
      path: '/register',
      component: () => import('@/pages/RegisterPage.vue'),
      meta: { public: true },
    },
    {
      path: '/verify-email',
      component: () => import('@/pages/VerifyEmailPage.vue'),
      meta: { public: true, allowAuthenticated: true },
    },
    { path: '/packages', component: () => import('@/pages/PackagesPage.vue') },
    {
      path: '/package/:name/details',
      component: () => import('@/pages/PackageDetailsPage.vue'),
    },
    {
      path: '/settings',
      component: () => import('@/pages/SettingsPage.vue'),
      children: [
        { path: '', redirect: '/settings/general' },
        {
          path: 'general',
          component: () => import('@/pages/settings/GeneralPage.vue'),
        },
        {
          path: 'users',
          component: () => import('@/pages/settings/UsersPage.vue'),
        },
        {
          path: 'tokens',
          component: () => import('@/pages/settings/TokensPage.vue'),
        },
        {
          path: 'database',
          component: () => import('@/pages/settings/DatabasePage.vue'),
        },
      ],
    },
  ],
});

router.beforeEach(async (to) => {
  const authenticated = await refreshAuthStatus();
  if (!authenticated && !to.meta.public) return '/login';
  if (authenticated && to.meta.public && !to.meta.allowAuthenticated)
    return '/';
});

export default router;
