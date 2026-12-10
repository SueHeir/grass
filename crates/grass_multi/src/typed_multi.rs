//! Compile-time-checked cross-namespace borrow parameters ([`MultiRes`] and [`MultiResMut`]).

use crate::multi::{MultiContext, Namespace, Participant};
use crate::Physics;
use grass_scheduler::SystemParam;
use std::any::{Any, TypeId};
use std::cell::{Ref, RefCell, RefMut};
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

/// Read-only borrow of resource `T` from sub-App `NS`.
// Drop order invariant: `inner` borrows from `_physics`, which borrows from `_participant`.
pub struct MultiRes<'w, T: 'static, NS: Namespace> {
    inner: Ref<'w, T>,
    _physics: Ref<'w, Box<dyn Physics>>,
    _participant: Participant,
    _ns: PhantomData<NS>,
}

impl<T: 'static, NS: Namespace> Deref for MultiRes<'_, T, NS> {
    type Target = T;
    #[inline(always)]
    fn deref(&self) -> &T {
        &self.inner
    }
}

impl<'res, T: 'static, NS: Namespace> SystemParam for MultiRes<'res, T, NS> {
    type Item<'new> = MultiRes<'new, T, NS>;
    fn retrieve<'r>(
        resources: &'r [RefCell<Box<dyn Any>>],
        index: usize,
        _local: &'r RefCell<Option<Box<dyn Any>>>,
    ) -> Self::Item<'r> {
        let context_guard = resources[index].borrow();
        let context = context_guard
            .downcast_ref::<MultiContext>()
            .expect("MultiRes: MultiContext resource type mismatch (impossible)");
        let participant = context.resolve(NS::NAME).unwrap_or_else(|| {
            panic!(
                "MultiRes: namespace `{}` is not registered on the parent App",
                NS::NAME
            )
        });
        drop(context_guard);
        let participant_cell = Rc::as_ptr(&participant);
        // SAFETY: `participant` is retained in the returned handle.
        let physics: Ref<'r, Box<dyn Physics>> = unsafe { (&*participant_cell).borrow() };
        physics.validate_resource_read(TypeId::of::<T>(), std::any::type_name::<T>());
        let inner_cell = physics.resource_cell(TypeId::of::<T>()).unwrap_or_else(|| {
            panic!(
                "MultiRes: sub-App `{}` has no resource of type `{}`",
                NS::NAME,
                std::any::type_name::<T>()
            )
        });

        // SAFETY: `inner_cell` belongs to `physics`, which is borrowed from `participant`.
        // Both `_physics` and `_participant` are stored in the returned `MultiRes` and dropped
        // after `inner`, keeping the pointed-to `RefCell` alive and immovable for `'r`.
        let inner_cell_extended: &'r RefCell<Box<dyn Any>> = unsafe { &*(inner_cell as *const _) };

        let inner = Ref::map(inner_cell_extended.borrow(), |b| {
            b.downcast_ref::<T>().expect(
                "MultiRes: resource type mismatch — registered as a different concrete type",
            )
        });

        MultiRes {
            inner,
            _physics: physics,
            _participant: participant,
            _ns: PhantomData,
        }
    }
    fn resource_type_id() -> Option<(TypeId, &'static str)> {
        Some((TypeId::of::<MultiContext>(), "grass_multi::MultiContext"))
    }
}

/// Mutable borrow of resource `T` from sub-App `NS`.
// Drop order invariant: `inner` borrows from `_physics`, which borrows from `_participant`.
pub struct MultiResMut<'w, T: 'static, NS: Namespace> {
    inner: RefMut<'w, T>,
    _physics: Ref<'w, Box<dyn Physics>>,
    _participant: Participant,
    _ns: PhantomData<NS>,
}

impl<T: 'static, NS: Namespace> Deref for MultiResMut<'_, T, NS> {
    type Target = T;
    #[inline(always)]
    fn deref(&self) -> &T {
        &self.inner
    }
}

impl<T: 'static, NS: Namespace> DerefMut for MultiResMut<'_, T, NS> {
    #[inline(always)]
    fn deref_mut(&mut self) -> &mut T {
        &mut self.inner
    }
}

impl<'res, T: 'static, NS: Namespace> SystemParam for MultiResMut<'res, T, NS> {
    type Item<'new> = MultiResMut<'new, T, NS>;
    fn retrieve<'r>(
        resources: &'r [RefCell<Box<dyn Any>>],
        index: usize,
        _local: &'r RefCell<Option<Box<dyn Any>>>,
    ) -> Self::Item<'r> {
        let context_guard = resources[index].borrow();
        let context = context_guard
            .downcast_ref::<MultiContext>()
            .expect("MultiResMut: MultiContext resource type mismatch (impossible)");
        let participant = context.resolve(NS::NAME).unwrap_or_else(|| {
            panic!(
                "MultiResMut: namespace `{}` is not registered on the parent App",
                NS::NAME
            )
        });
        drop(context_guard);
        let participant_cell = Rc::as_ptr(&participant);
        // SAFETY: `participant` is retained in the returned handle and dropped after `_physics`.
        let physics: Ref<'r, Box<dyn Physics>> = unsafe { (&*participant_cell).borrow() };
        physics.mark_resource_written(TypeId::of::<T>());
        let inner_cell = physics.resource_cell(TypeId::of::<T>()).unwrap_or_else(|| {
            panic!(
                "MultiResMut: sub-App `{}` has no resource of type `{}`",
                NS::NAME,
                std::any::type_name::<T>()
            )
        });

        // SAFETY: Same lifetime-extension invariant as `MultiRes::retrieve`.
        let inner_cell_extended: &'r RefCell<Box<dyn Any>> = unsafe { &*(inner_cell as *const _) };

        let inner = RefMut::map(inner_cell_extended.borrow_mut(), |b| {
            b.downcast_mut::<T>().expect(
                "MultiResMut: resource type mismatch — registered as a different concrete type",
            )
        });

        MultiResMut {
            inner,
            _physics: physics,
            _participant: participant,
            _ns: PhantomData,
        }
    }
    fn resource_type_id() -> Option<(TypeId, &'static str)> {
        Some((TypeId::of::<MultiContext>(), "grass_multi::MultiContext"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AppPhysics, Multi, SubApps};
    use grass_app::App;

    struct ChildNs;
    impl Namespace for ChildNs {
        const NAME: &'static str = "child";
    }

    struct Alpha(i32);
    struct Beta(Vec<i32>);

    fn make_subapps() -> (SubApps, Vec<RefCell<Box<dyn Any>>>) {
        let mut child = App::new();
        child.add_resource(Alpha(10));
        child.add_resource(Beta(vec![1, 2]));
        let mut subapps = SubApps::new();
        subapps.register(Box::new(AppPhysics::new("child".to_string(), child)));
        let ctx = subapps.context();
        let resources: Vec<RefCell<Box<dyn Any>>> = vec![RefCell::new(Box::new(ctx))];
        (subapps, resources)
    }

    #[test]
    fn multi_and_typed_multi_same_namespace_disjoint_and_shared_aliasing() {
        let (_subapps, resources) = make_subapps();
        let local = RefCell::new(None);

        // Simultaneous shared MultiRef + disjoint MultiMut on the same namespace.
        {
            let world = <Multi as SystemParam>::retrieve(&resources, 0, &local);
            let a1 = world.expect_read::<Alpha>("child");
            let a2 = world.expect_read::<Alpha>("child");
            let mut b = world.expect_write::<Beta>("child");
            b.0.push(a1.0 + a2.0);
            assert_eq!(a1.0, 10);
            assert_eq!(a2.0, 10);
            assert_eq!(b.0, vec![1, 2, 20]);
        }

        // Simultaneous shared MultiRes + disjoint MultiResMut on the same namespace.
        {
            let a1 = <MultiRes<Alpha, ChildNs> as SystemParam>::retrieve(&resources, 0, &local);
            let a2 = <MultiRes<Alpha, ChildNs> as SystemParam>::retrieve(&resources, 0, &local);
            let mut b =
                <MultiResMut<Beta, ChildNs> as SystemParam>::retrieve(&resources, 0, &local);
            b.0.push(a1.0 + a2.0 + 1);
            assert_eq!(a1.0, 10);
            assert_eq!(a2.0, 10);
            assert_eq!(b.0, vec![1, 2, 20, 21]);
        }
    }

    #[test]
    fn multi_handles_drop_order_when_sole_participant_owner() {
        // MultiRef sole owner after SubApps is dropped.
        {
            let (subapps, resources) = make_subapps();
            let local = RefCell::new(None);
            let world = <Multi as SystemParam>::retrieve(&resources, 0, &local);
            let handle = world.expect_read::<Alpha>("child");
            drop(subapps);
            assert_eq!(handle.0, 10);
            drop(handle);
        }

        // MultiMut sole owner after SubApps is dropped.
        {
            let (subapps, resources) = make_subapps();
            let local = RefCell::new(None);
            let world = <Multi as SystemParam>::retrieve(&resources, 0, &local);
            let mut handle = world.expect_write::<Beta>("child");
            drop(subapps);
            handle.0.push(99);
            assert_eq!(handle.0, vec![1, 2, 99]);
            drop(handle);
        }

        // MultiRes sole owner after SubApps is dropped.
        {
            let (subapps, resources) = make_subapps();
            let local = RefCell::new(None);
            let handle = <MultiRes<Alpha, ChildNs> as SystemParam>::retrieve(&resources, 0, &local);
            drop(subapps);
            assert_eq!(handle.0, 10);
            drop(handle);
        }

        // MultiResMut sole owner after SubApps is dropped.
        {
            let (subapps, resources) = make_subapps();
            let local = RefCell::new(None);
            let mut handle =
                <MultiResMut<Beta, ChildNs> as SystemParam>::retrieve(&resources, 0, &local);
            drop(subapps);
            handle.0.push(100);
            assert_eq!(handle.0, vec![1, 2, 100]);
            drop(handle);
        }
    }

    #[test]
    fn multi_handles_unwind_cleanly_on_panic() {
        let (_subapps, resources) = make_subapps();
        let local = RefCell::new(None);

        // Panic while holding live MultiRes and MultiResMut handles.
        let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let a = <MultiRes<Alpha, ChildNs> as SystemParam>::retrieve(&resources, 0, &local);
            let mut b =
                <MultiResMut<Beta, ChildNs> as SystemParam>::retrieve(&resources, 0, &local);
            b.0.push(a.0);
            panic!("unwind with live MultiRes/MultiResMut");
        }));
        assert!(unwound.is_err());

        // Panic inside retrieve (conflicting mutable borrow of the same resource).
        let conflict = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _b1 = <MultiResMut<Beta, ChildNs> as SystemParam>::retrieve(&resources, 0, &local);
            let _b2 = <MultiResMut<Beta, ChildNs> as SystemParam>::retrieve(&resources, 0, &local);
        }));
        assert!(conflict.is_err());

        // Panic inside retrieve (missing resource) drops local `physics` before `participant`.
        struct Missing;
        let missing = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _m = <MultiRes<Missing, ChildNs> as SystemParam>::retrieve(&resources, 0, &local);
        }));
        assert!(missing.is_err());

        // All inner RefCell borrows must be released after every unwind.
        let b = <MultiRes<Beta, ChildNs> as SystemParam>::retrieve(&resources, 0, &local);
        assert_eq!(b.0, vec![1, 2, 10]);
    }
}
